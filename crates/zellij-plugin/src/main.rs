use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::PathBuf;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use zellij_mcp_plugin::capture::{CaptureEngine, RenderedPane};
use zellij_mcp_plugin::config::normalize_configuration;
use zellij_mcp_plugin::pane_tracking::{PaneTracker, RawPaneKey};
use zellij_mcp_plugin::state::{ConsentState, PaneRow, PermissionUiState};
use zellij_mcp_plugin::ui;
use zellij_mcp_shared::{
    append_jsonl_records, compact_jsonl_records, BufferBounds, CaptureRecord, PaneIdentity,
    PaneKind, PluginPermissionState, PluginStatus, WatchRequest, WatchRequestState,
    WatchRequestStatus, WatchState, CAPTURES_FILE, PLUGIN_STATUS_FILE, WATCH_REQUEST_FILE,
    WATCH_REQUEST_STATUS_FILE,
};
use zellij_tile::prelude::*;

const DEFAULT_STATE_DIR: &str = "/host/target/zellij-mcp-spike-live";
const WATCH_REQUEST_TTL_MS: u64 = 5 * 60 * 1000;
const MAX_CAPTURE_RECORDS: usize = 1024;
const CAPTURE_COMPACTION_INTERVAL: usize = 128;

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
    pane_tracker: PaneTracker,
    diagnostics_enabled: bool,
    capture_records_since_compaction: usize,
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
        self.clear_ephemeral_capture_store();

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
                self.publish_plugin_status();
                set_timeout(1.0);
                true
            }
            Event::PermissionRequestResult(PermissionStatus::Denied) => {
                self.state.permission = PermissionUiState::Denied;
                self.publish_plugin_status();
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
                        let observation = self.pane_tracker.observe(key, &fingerprint);
                        panes.push(PaneRow {
                            identity: PaneIdentity::new(
                                self.session_id.clone(),
                                tab_id,
                                pane.id,
                                PaneKind::Terminal,
                                observation.generation,
                                observation.fingerprint,
                            ),
                            title: pane.title,
                            command: pane.terminal_command,
                            cwd: None,
                            focused: pane.is_focused,
                        });
                    }
                }
                self.pane_tracker
                    .mark_presence(|key| seen_panes.contains(&key));
                let watch_state_changed = self.state.replace_panes(panes);
                self.sync_watched_pane_markers();
                if watch_state_changed {
                    self.publish_current_watch_records();
                } else {
                    self.publish_plugin_status();
                }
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
                self.publish_plugin_status();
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
                if let Some(identity) = self.state.watch_focused() {
                    self.mark_watched_pane(&identity);
                    publish_watch_state = true;
                }
            }
            "zellij-mcp-unwatch-focused" => {
                if let Some(identity) = self.state.revoke_focused_or_only_watched() {
                    self.unmark_watched_pane(&identity);
                    self.publish_revoked_request_status(&identity);
                }
                publish_watch_state = true;
            }
            "zellij-mcp-approve-request" => self.approve_pending_request(),
            "zellij-mcp-deny-request" => self.deny_pending_request(),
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
            self.publish_plugin_status();
        }

        true
    }

    fn render(&mut self, _rows: usize, _cols: usize) {
        ui::render(
            &self.state,
            &self.session_id,
            &self.state_dir.display().to_string(),
        );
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

    fn handle_key(&mut self, key: KeyWithModifier) {
        if !key.key_modifiers.is_empty() {
            return;
        }

        if self.state.pending_prompt().is_none() {
            self.handle_controller_key(key);
            return;
        }

        match key.bare_key {
            BareKey::Char('y') | BareKey::Enter => self.approve_pending_request(),
            BareKey::Char('j') => {
                if self
                    .state
                    .pending_prompt()
                    .is_some_and(|prompt| prompt.identity.is_none())
                {
                    self.state.move_selection(1);
                }
            }
            BareKey::Char('k') => {
                if self
                    .state
                    .pending_prompt()
                    .is_some_and(|prompt| prompt.identity.is_none())
                {
                    self.state.move_selection(-1);
                }
            }
            BareKey::Char('n') | BareKey::Esc => self.deny_pending_request(),
            _ => {}
        }
    }

    fn handle_controller_key(&mut self, key: KeyWithModifier) {
        match key.bare_key {
            BareKey::Char('j') => self.state.move_selection(1),
            BareKey::Char('k') => self.state.move_selection(-1),
            BareKey::Char('w') => {
                if let Some(identity) = self.state.watch_selected() {
                    self.mark_watched_pane(&identity);
                    self.publish_current_watch_records();
                    hide_self();
                }
            }
            BareKey::Char('u') => {
                if let Some(identity) = self.state.unwatch_selected() {
                    self.unmark_watched_pane(&identity);
                    self.publish_revoked_request_status(&identity);
                    self.publish_current_watch_records();
                    hide_self();
                }
            }
            _ => {}
        }
    }

    fn approve_pending_request(&mut self) {
        if self.active_request_is_expired() {
            if let Some(request) = self.active_request.clone() {
                self.publish_request_status(
                    &request,
                    None,
                    WatchRequestState::Expired,
                    "watch request expired before user approval",
                );
            }
            self.state.cancel_pending();
            self.clear_watch_request();
            self.publish_plugin_status();
            hide_self();
            return;
        }

        if let Some(identity) = self.state.confirm_pending() {
            self.mark_watched_pane(&identity);
            match self.state.watch_state(&identity) {
                WatchState::Watched => {
                    if let Some(request) = self.active_request.clone() {
                        self.request_by_identity
                            .insert(identity.clone(), request.clone());
                        self.publish_request_status(
                            &request,
                            Some(&identity),
                            WatchRequestState::Approved,
                            "user approved pane watch",
                        );
                    }
                }
                WatchState::Stale => {
                    if let Some(request) = self.active_request.clone() {
                        self.publish_request_status(
                            &request,
                            Some(&identity),
                            WatchRequestState::Stale,
                            "pane disappeared before user approval",
                        );
                    }
                }
                _ => {}
            }
        }
        self.clear_watch_request();
        self.publish_current_watch_records();
        hide_self();
    }

    fn deny_pending_request(&mut self) {
        if let Some(request) = self.active_request.clone() {
            self.publish_request_status(
                &request,
                None,
                WatchRequestState::Denied,
                "user denied pane watch",
            );
        }
        self.state.cancel_pending();
        self.clear_watch_request();
        self.publish_plugin_status();
        hide_self();
    }

    fn poll_watch_request(&mut self) {
        let path = self.state_dir.join(WATCH_REQUEST_FILE);
        let Ok(data) = fs::read_to_string(path) else {
            return;
        };
        let Ok(request) = serde_json::from_str::<WatchRequest>(&data) else {
            return;
        };
        if request_is_expired(&request) {
            self.publish_request_status(
                &request,
                None,
                WatchRequestState::Expired,
                "watch request expired before user approval",
            );
            self.clear_watch_request();
            self.publish_plugin_status();
            hide_self();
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
                None,
                WatchRequestState::Stale,
                "requested pane is not available in Zellij",
            );
            self.clear_watch_request();
            self.publish_plugin_status();
        }
    }

    fn clear_watch_request(&mut self) {
        let _ = fs::remove_file(self.state_dir.join(WATCH_REQUEST_FILE));
        self.active_request_id = None;
        self.active_request = None;
    }

    fn clear_ephemeral_capture_store(&self) {
        // Consent is intentionally plugin-instance local for v1. A restarted plugin
        // must not let old watched capture records become readable again.
        let _ = fs::write(self.state_dir.join(CAPTURES_FILE), b"");
    }

    fn active_request_is_expired(&self) -> bool {
        self.active_request.as_ref().is_some_and(request_is_expired)
    }

    fn publish_current_watch_records(&mut self) {
        let records = self
            .capture
            .watch_state_records(self.state.watches(), now_millis());
        self.publish_records(&records);
        self.publish_plugin_status();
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
                Some(identity),
                WatchRequestState::Revoked,
                "user revoked pane watch",
            );
        }
    }

    fn publish_stale_request_status(&mut self, identity: &PaneIdentity) {
        if let Some(request) = self.request_by_identity.remove(identity) {
            self.publish_request_status(
                &request,
                Some(identity),
                WatchRequestState::Stale,
                "watched pane is no longer available",
            );
        }
    }

    fn publish_request_status(
        &self,
        request: &WatchRequest,
        identity: Option<&PaneIdentity>,
        state: WatchRequestState,
        message: &str,
    ) {
        let status = WatchRequestStatus {
            request_id: request.request_id.clone(),
            tab_id: identity.map(|identity| identity.tab_id).or(request.tab_id),
            pane_id: identity
                .map(|identity| identity.pane_id)
                .or(request.pane_id),
            requester: request.requester.clone(),
            label: request.label.clone(),
            requested_at_ms: request.requested_at_ms,
            updated_at_ms: now_millis(),
            state,
            message: message.to_owned(),
        };

        let path = self.state_dir.join(WATCH_REQUEST_STATUS_FILE);
        let Ok(data) = serde_json::to_vec(&status) else {
            return;
        };
        let _ = fs::write(path, data);
    }

    fn publish_records(&mut self, records: &[CaptureRecord]) {
        if records.is_empty() {
            return;
        }

        let captures = self.state_dir.join(CAPTURES_FILE);
        let lines = records
            .iter()
            .filter_map(|record| serde_json::to_string(record).ok())
            .collect::<Vec<_>>();
        if append_jsonl_records(&captures, &lines).is_ok() {
            self.capture_records_since_compaction += lines.len();
            if self.capture_records_since_compaction >= CAPTURE_COMPACTION_INTERVAL {
                let _ = compact_jsonl_records(&captures, MAX_CAPTURE_RECORDS);
                self.capture_records_since_compaction = 0;
            }
        }
    }

    fn publish_plugin_status(&self) {
        let status = PluginStatus {
            session_id: self.session_id.clone(),
            updated_at_ms: now_millis(),
            permission: match self.state.permission {
                PermissionUiState::Pending => PluginPermissionState::Pending,
                PermissionUiState::Granted => PluginPermissionState::Granted,
                PermissionUiState::Denied => PluginPermissionState::Denied,
            },
            pane_count: self.state.panes().len(),
            watched_count: self.state.watched_count(),
        };
        let path = self.state_dir.join(PLUGIN_STATUS_FILE);
        let Ok(data) = serde_json::to_vec(&status) else {
            return;
        };
        let _ = fs::write(path, data);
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
