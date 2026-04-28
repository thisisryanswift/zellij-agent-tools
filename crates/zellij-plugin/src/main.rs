use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zellij_mcp_plugin::capture::{CaptureEngine, CaptureRecord, RenderedPane};
use zellij_mcp_plugin::config::normalize_configuration;
use zellij_mcp_plugin::state::{ConsentState, PaneRow, PermissionUiState};
use zellij_mcp_plugin::ui;
use zellij_mcp_shared::{
    BufferBounds, PaneIdentity, PaneKind, WatchRequest, WatchRequestState, WatchRequestStatus,
    WatchState,
};
use zellij_tile::prelude::*;

const DEFAULT_STATE_DIR: &str = "/host/target/zellij-mcp-spike-live";
const WATCH_REQUEST_TTL_MS: u64 = 5 * 60 * 1000;

#[derive(Default)]
struct Plugin {
    state: ConsentState,
    capture: CaptureEngine,
    session_id: String,
    state_dir: PathBuf,
    active_request_id: Option<String>,
    active_request: Option<WatchRequest>,
    request_by_identity: HashMap<PaneIdentity, WatchRequest>,
    original_titles: HashMap<PaneIdentity, String>,
    pane_generations: HashMap<RawPaneKey, PaneGeneration>,
    diagnostics_enabled: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct RawPaneKey {
    tab_id: u32,
    pane_id: u32,
}

#[derive(Debug, Clone)]
struct PaneGeneration {
    generation: u64,
    fingerprint: String,
    present: bool,
}

struct RenderDiagnostic {
    pane_id: u32,
    viewport_lines: usize,
    matched_identity: bool,
    watch_state: Option<WatchState>,
}

register_plugin!(Plugin);

impl ZellijPlugin for Plugin {
    fn load(&mut self, configuration: BTreeMap<String, String>) {
        self.apply_configuration(configuration);
        self.capture = CaptureEngine::new(BufferBounds::new(512, 8 * 1024));

        subscribe(&[
            EventType::PaneUpdate,
            EventType::PaneRenderReport,
            EventType::PermissionRequestResult,
            EventType::PluginConfigurationChanged,
            EventType::Key,
            EventType::Timer,
        ]);
        request_permission(&[
            PermissionType::ReadApplicationState,
            PermissionType::ReadPaneContents,
            PermissionType::ReadCliPipes,
            PermissionType::ChangeApplicationState,
        ]);
        set_timeout(1.0);
    }

    fn update(&mut self, event: Event) -> bool {
        match event {
            Event::PermissionRequestResult(PermissionStatus::Granted) => {
                self.state.permission = PermissionUiState::Granted;
                set_timeout(1.0);
                true
            }
            Event::PermissionRequestResult(PermissionStatus::Denied) => {
                self.state.permission = PermissionUiState::Denied;
                true
            }
            Event::PluginConfigurationChanged(configuration) => {
                self.apply_configuration(configuration);
                true
            }
            Event::PaneUpdate(manifest) => {
                let mut seen_panes = HashSet::new();
                let mut panes = Vec::new();
                for (tab_id, pane_infos) in manifest.panes {
                    let tab_id = tab_id as u32;
                    for pane in pane_infos {
                        if pane.is_plugin {
                            continue;
                        }

                        let fingerprint = pane_fingerprint(&pane);
                        let key = RawPaneKey {
                            tab_id,
                            pane_id: pane.id,
                        };
                        seen_panes.insert(key);
                        let generation = self.generation_for_pane(key, &fingerprint);
                        panes.push(PaneRow {
                            identity: PaneIdentity::new(
                                self.session_id.clone(),
                                tab_id,
                                pane.id,
                                PaneKind::Terminal,
                                generation,
                                fingerprint,
                            ),
                            title: pane.title,
                            command: pane.terminal_command,
                            cwd: None,
                            focused: pane.is_focused,
                        });
                    }
                }
                for (key, generation) in &mut self.pane_generations {
                    generation.present = seen_panes.contains(key);
                }
                self.state.replace_panes(panes);
                self.sync_watched_pane_markers();
                true
            }
            Event::PaneRenderReport(report)
                if self.state.permission == PermissionUiState::Granted =>
            {
                let mut diagnostics = Vec::new();
                let rendered_panes = report
                    .into_iter()
                    .filter_map(|(pane_id, contents)| {
                        let PaneId::Terminal(raw_pane_id) = pane_id else {
                            return None;
                        };
                        let identity = self
                            .state
                            .pane_identity_for_terminal_id(raw_pane_id)
                            .cloned();
                        diagnostics.push(RenderDiagnostic {
                            pane_id: raw_pane_id,
                            viewport_lines: contents.viewport.len(),
                            matched_identity: identity.is_some(),
                            watch_state: identity
                                .as_ref()
                                .map(|identity| self.state.watch_state(identity)),
                        });
                        let identity = identity?;

                        Some(RenderedPane {
                            identity,
                            viewport: contents.viewport,
                        })
                    })
                    .collect::<Vec<_>>();
                self.publish_render_diagnostics(&diagnostics);
                let records = self.capture.capture_render_report(
                    self.state.watches(),
                    rendered_panes,
                    now_millis(),
                );
                self.publish_records(&records);
                !records.is_empty()
            }
            Event::Timer(_) => {
                self.poll_watch_request();
                self.publish_watch_state_heartbeat();
                set_timeout(1.0);
                true
            }
            Event::Key(key) => {
                self.handle_key(key);
                true
            }
            _ => false,
        }
    }

    fn pipe(&mut self, pipe_message: PipeMessage) -> bool {
        let mut publish_watch_state = false;
        match pipe_message.name.as_str() {
            "zellij-mcp-watch-focused" => {
                self.state.request_watch_focused();
                if self.state.pending_prompt().is_some() {
                    show_self(false);
                }
            }
            "zellij-mcp-unwatch-focused" => {
                if let Some(identity) = self.state.revoke_focused_or_only_watched() {
                    self.unmark_watched_pane(&identity);
                    self.publish_revoked_request_status(&identity);
                }
                publish_watch_state = true;
            }
            "zellij-mcp-show-status" => show_self(false),
            "zellij-mcp-hide-status" => hide_self(),
            _ => {
                self.state.notice = Some(format!("Unknown command: {}", pipe_message.name));
            }
        }

        if publish_watch_state {
            let records = self
                .capture
                .watch_state_records(self.state.watches(), now_millis());
            self.publish_records(&records);
        }

        true
    }

    fn render(&mut self, _rows: usize, _cols: usize) {
        ui::render(&self.state, &self.state_dir.display().to_string());
    }
}

impl Plugin {
    fn apply_configuration(&mut self, configuration: BTreeMap<String, String>) {
        let configuration = normalize_configuration(configuration);

        self.session_id = configuration
            .get("session_id")
            .cloned()
            .unwrap_or_else(|| "zellij-session".to_owned());
        self.state_dir = configuration
            .get("state_dir")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(DEFAULT_STATE_DIR));
        self.diagnostics_enabled = configuration
            .get("render_diagnostics")
            .is_some_and(|value| value == "true" || value == "1");
    }

    fn generation_for_pane(&mut self, key: RawPaneKey, fingerprint: &str) -> u64 {
        let generation = self
            .pane_generations
            .entry(key)
            .and_modify(|tracked| {
                if !tracked.present || tracked.fingerprint != fingerprint {
                    tracked.generation = tracked.generation.saturating_add(1);
                    tracked.fingerprint = fingerprint.to_owned();
                }
                tracked.present = true;
            })
            .or_insert_with(|| PaneGeneration {
                generation: 0,
                fingerprint: fingerprint.to_owned(),
                present: true,
            });
        generation.generation
    }

    fn handle_key(&mut self, key: KeyWithModifier) {
        if self.state.pending_prompt().is_none() || !key.key_modifiers.is_empty() {
            return;
        }

        match key.bare_key {
            BareKey::Char('y') | BareKey::Enter => {
                if self.active_request_is_expired() {
                    if let Some(request) = self.active_request.clone() {
                        self.publish_request_status(
                            &request,
                            WatchRequestState::Expired,
                            "watch request expired before user approval",
                        );
                    }
                    self.state.cancel_pending();
                    self.clear_watch_request();
                    return;
                }
                let approved_identity = self
                    .state
                    .pending_prompt()
                    .map(|prompt| prompt.identity.clone());
                self.state.confirm_pending();
                if let Some(identity) = approved_identity {
                    self.mark_watched_pane(&identity);
                    match self.state.watch_state(&identity) {
                        WatchState::Watched => {
                            if let Some(request) = self.active_request.clone() {
                                self.request_by_identity.insert(identity, request.clone());
                                self.publish_request_status(
                                    &request,
                                    WatchRequestState::Approved,
                                    "user approved pane watch",
                                );
                            }
                        }
                        WatchState::Stale => {
                            if let Some(request) = self.active_request.clone() {
                                self.publish_request_status(
                                    &request,
                                    WatchRequestState::Stale,
                                    "pane disappeared before user approval",
                                );
                            }
                        }
                        _ => {}
                    }
                }
                self.clear_watch_request();
                let records = self
                    .capture
                    .watch_state_records(self.state.watches(), now_millis());
                self.publish_records(&records);
            }
            BareKey::Char('n') | BareKey::Esc => {
                if let Some(request) = self.active_request.clone() {
                    self.publish_request_status(
                        &request,
                        WatchRequestState::Denied,
                        "user denied pane watch",
                    );
                }
                self.state.cancel_pending();
                self.clear_watch_request();
            }
            _ => {}
        }
    }

    fn poll_watch_request(&mut self) {
        let path = self.state_dir.join("watch-request.json");
        let Ok(data) = fs::read_to_string(path) else {
            return;
        };
        let Ok(request) = serde_json::from_str::<WatchRequest>(&data) else {
            return;
        };
        if request_is_expired(&request) {
            self.publish_request_status(
                &request,
                WatchRequestState::Expired,
                "watch request expired before user approval",
            );
            self.clear_watch_request();
            return;
        }
        if self.active_request_id.as_deref() == Some(request.request_id.as_str()) {
            return;
        }

        let request_id = request.request_id.clone();
        if self.state.request_watch_from_agent(request.clone()) {
            self.active_request_id = Some(request_id);
            self.active_request = Some(request);
            show_self(false);
        } else {
            self.publish_request_status(
                &request,
                WatchRequestState::Stale,
                "requested pane is not available in Zellij",
            );
            self.clear_watch_request();
        }
    }

    fn clear_watch_request(&mut self) {
        let _ = fs::remove_file(self.state_dir.join("watch-request.json"));
        self.active_request_id = None;
        self.active_request = None;
    }

    fn active_request_is_expired(&self) -> bool {
        self.active_request.as_ref().is_some_and(request_is_expired)
    }

    fn publish_watch_state_heartbeat(&mut self) {
        if self.state.watches().is_empty() {
            return;
        }

        let records = self
            .capture
            .watch_state_records(self.state.watches(), now_millis());
        self.publish_records(&records);
    }

    fn mark_watched_pane(&mut self, identity: &PaneIdentity) {
        let Some(pane) = self.state.pane_by_identity(identity) else {
            return;
        };
        let original_title = pane
            .title
            .strip_prefix("WATCHED | ")
            .unwrap_or(&pane.title)
            .to_owned();
        self.original_titles
            .entry(identity.clone())
            .or_insert_with(|| original_title.clone());
        rename_terminal_pane(identity.pane_id, format!("WATCHED | {original_title}"));
    }

    fn unmark_watched_pane(&mut self, identity: &PaneIdentity) {
        let title = self.original_titles.remove(identity).or_else(|| {
            self.state.pane_by_identity(identity).map(|pane| {
                pane.title
                    .strip_prefix("WATCHED | ")
                    .unwrap_or(&pane.title)
                    .to_owned()
            })
        });

        if let Some(title) = title {
            rename_terminal_pane(identity.pane_id, title);
        }
    }

    fn sync_watched_pane_markers(&mut self) {
        let watched: HashSet<PaneIdentity> = self
            .state
            .watches()
            .iter()
            .filter(|watch| watch.state == zellij_mcp_shared::WatchState::Watched)
            .map(|watch| watch.identity.clone())
            .collect();

        for identity in &watched {
            if !self.original_titles.contains_key(identity) {
                self.mark_watched_pane(identity);
            }
        }

        for identity in self.original_titles.keys().cloned().collect::<Vec<_>>() {
            if watched.contains(&identity) {
                continue;
            }

            if self.state.pane_by_identity(&identity).is_some() {
                if self.state.watch_state(&identity) == WatchState::Stale {
                    self.publish_stale_request_status(&identity);
                }
                self.unmark_watched_pane(&identity);
            } else {
                self.publish_stale_request_status(&identity);
                self.original_titles.remove(&identity);
            }
        }
    }

    fn publish_revoked_request_status(&mut self, identity: &PaneIdentity) {
        if let Some(request) = self.request_by_identity.remove(identity) {
            self.publish_request_status(
                &request,
                WatchRequestState::Revoked,
                "user revoked pane watch",
            );
        }
    }

    fn publish_stale_request_status(&mut self, identity: &PaneIdentity) {
        if let Some(request) = self.request_by_identity.remove(identity) {
            self.publish_request_status(
                &request,
                WatchRequestState::Stale,
                "watched pane is no longer available",
            );
        }
    }

    fn publish_request_status(
        &self,
        request: &WatchRequest,
        state: WatchRequestState,
        message: &str,
    ) {
        let status = WatchRequestStatus {
            request_id: request.request_id.clone(),
            tab_id: request.tab_id,
            pane_id: request.pane_id,
            label: request.label.clone(),
            requested_at_ms: request.requested_at_ms,
            updated_at_ms: now_millis(),
            state,
            message: message.to_owned(),
        };

        let path = self.state_dir.join("watch-request-status.json");
        let Ok(data) = serde_json::to_vec(&status) else {
            return;
        };
        let _ = fs::write(path, data);
    }

    fn publish_records(&self, records: &[CaptureRecord]) {
        if records.is_empty() {
            return;
        }

        let captures = self.state_dir.join("captures.jsonl");
        let Ok(mut file) = OpenOptions::new().append(true).open(captures) else {
            return;
        };

        for record in records {
            let Ok(line) = serde_json::to_string(record) else {
                continue;
            };
            let _ = writeln!(file, "{line}");
        }
    }

    fn publish_render_diagnostics(&self, diagnostics: &[RenderDiagnostic]) {
        if !self.diagnostics_enabled || self.state.watches().is_empty() {
            return;
        }

        let path = self.state_dir.join("render-diagnostics.jsonl");
        let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) else {
            return;
        };
        let watched_count = self
            .state
            .watches()
            .iter()
            .filter(|watch| watch.state == WatchState::Watched)
            .count();
        let matched_count = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.matched_identity)
            .count();
        let watched_render_count = diagnostics
            .iter()
            .filter(|diagnostic| diagnostic.watch_state == Some(WatchState::Watched))
            .count();

        for diagnostic in diagnostics {
            let line = serde_json::json!({
                "captured_at_ms": now_millis(),
                "pane_id": diagnostic.pane_id,
                "viewport_lines": diagnostic.viewport_lines,
                "matched_identity": diagnostic.matched_identity,
                "watch_state": diagnostic.watch_state,
                "watched_count": watched_count,
                "matched_count": matched_count,
                "watched_render_count": watched_render_count,
            });
            let _ = writeln!(file, "{line}");
        }
    }
}

fn pane_fingerprint(pane: &PaneInfo) -> String {
    let title = pane.title.strip_prefix("WATCHED | ").unwrap_or(&pane.title);
    format!(
        "{}:{}",
        title,
        pane.terminal_command.as_deref().unwrap_or_default()
    )
}

fn request_is_expired(request: &WatchRequest) -> bool {
    now_millis().saturating_sub(request.requested_at_ms) > WATCH_REQUEST_TTL_MS
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis() as u64
}
