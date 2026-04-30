use std::collections::HashMap;

use zellij_mcp_shared::{
    BufferBounds, CaptureRecord, Cursor, OutputBuffer, PaneIdentity, WatchState,
};

use crate::state::WatchRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPane {
    pub identity: PaneIdentity,
    pub viewport: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct CaptureEngine {
    bounds: BufferBounds,
    buffers: HashMap<PaneIdentity, OutputBuffer>,
    last_viewports: HashMap<PaneIdentity, Vec<String>>,
    consent_epochs: HashMap<PaneIdentity, u64>,
}

impl CaptureEngine {
    pub fn new(bounds: BufferBounds) -> Self {
        Self {
            bounds,
            buffers: HashMap::new(),
            last_viewports: HashMap::new(),
            consent_epochs: HashMap::new(),
        }
    }

    pub fn capture_render_report(
        &mut self,
        watches: &[WatchRecord],
        rendered_panes: impl IntoIterator<Item = RenderedPane>,
        captured_at_ms: u64,
    ) -> Vec<CaptureRecord> {
        let watch_records: HashMap<&PaneIdentity, &WatchRecord> = watches
            .iter()
            .map(|watch| (&watch.identity, watch))
            .collect();
        let mut records = Vec::new();

        for rendered in rendered_panes {
            let Some(watch) = watch_records.get(&rendered.identity) else {
                continue;
            };
            if watch.state != WatchState::Watched {
                self.reset_pane(&rendered.identity);
                continue;
            }

            let viewport = rendered
                .viewport
                .iter()
                .map(|line| normalize_line(line))
                .collect::<Vec<_>>();

            if self.consent_epochs.get(&rendered.identity) != Some(&watch.consent_epoch) {
                self.consent_epochs
                    .insert(rendered.identity.clone(), watch.consent_epoch);
                self.last_viewports
                    .insert(rendered.identity.clone(), viewport);
                self.buffers.remove(&rendered.identity);
                continue;
            }

            let Some(previous_viewport) = self.last_viewports.get(&rendered.identity) else {
                self.last_viewports
                    .insert(rendered.identity.clone(), viewport);
                continue;
            };

            let new_lines = viewport_delta(previous_viewport, &viewport);
            self.last_viewports
                .insert(rendered.identity.clone(), viewport.clone());
            if new_lines.is_empty() {
                continue;
            }

            let buffer = self
                .buffers
                .entry(rendered.identity.clone())
                .or_insert_with(|| OutputBuffer::new(self.bounds));
            let previous_cursor = Cursor::after(buffer.stats().newest_seq);

            for line in new_lines {
                buffer.append_line(line);
            }

            if let Ok(read) = buffer.read_after(previous_cursor) {
                if !read.lines.is_empty() {
                    records.push(CaptureRecord {
                        captured_at: captured_at_ms / 1000,
                        captured_at_ms,
                        pane: rendered.identity,
                        consent_epoch: watch.consent_epoch,
                        watch_state: WatchState::Watched,
                        read,
                    });
                }
            }
        }

        records
    }

    pub fn watch_state_records(
        &mut self,
        watches: &[WatchRecord],
        captured_at_ms: u64,
    ) -> Vec<CaptureRecord> {
        watches
            .iter()
            .map(|watch| {
                let buffer = self
                    .buffers
                    .entry(watch.identity.clone())
                    .or_insert_with(|| OutputBuffer::new(self.bounds));
                let cursor = Cursor::after(buffer.stats().newest_seq);
                let read = buffer.read_after(cursor).expect("fresh cursor is valid");

                CaptureRecord {
                    captured_at: captured_at_ms / 1000,
                    captured_at_ms,
                    pane: watch.identity.clone(),
                    consent_epoch: watch.consent_epoch,
                    watch_state: watch.state,
                    read,
                }
            })
            .collect()
    }

    fn reset_pane(&mut self, identity: &PaneIdentity) {
        self.buffers.remove(identity);
        self.last_viewports.remove(identity);
        self.consent_epochs.remove(identity);
    }

    pub fn stats_for(&self, identity: &PaneIdentity) -> Option<zellij_mcp_shared::BufferStats> {
        self.buffers.get(identity).map(OutputBuffer::stats)
    }
}

impl Default for CaptureEngine {
    fn default() -> Self {
        Self::new(BufferBounds::default())
    }
}

pub fn normalize_line(line: &str) -> String {
    let mut normalized = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();

    while let Some(character) = chars.next() {
        if character == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if ('@'..='~').contains(&next) {
                        break;
                    }
                }
            }
            continue;
        }

        if character.is_control() && character != '\t' {
            continue;
        }

        normalized.push(character);
    }

    normalized
}

fn viewport_delta(previous: &[String], current: &[String]) -> Vec<String> {
    if previous == current {
        return Vec::new();
    }
    if previous.is_empty() {
        return current.to_vec();
    }

    let max_overlap = previous.len().min(current.len());
    for overlap in (1..=max_overlap).rev() {
        if previous[previous.len() - overlap..] == current[..overlap] {
            return current[overlap..].to_vec();
        }
    }
    if current.len() > previous.len()
        && previous
            .iter()
            .take(previous.len().saturating_sub(1))
            .eq(current.iter().take(previous.len().saturating_sub(1)))
    {
        return current[previous.len()..].to_vec();
    }
    if current.len() > 1 && current.first() != previous.first() {
        return current[1..].to_vec();
    }

    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use zellij_mcp_shared::PaneKind;

    fn identity(pane_id: u32) -> PaneIdentity {
        PaneIdentity::new(
            "session",
            1,
            pane_id,
            PaneKind::Terminal,
            1,
            format!("pane-{pane_id}"),
        )
    }

    fn watch(identity: &PaneIdentity, state: WatchState) -> WatchRecord {
        watch_epoch(identity, state, 1)
    }

    fn watch_epoch(identity: &PaneIdentity, state: WatchState, consent_epoch: u64) -> WatchRecord {
        WatchRecord {
            identity: identity.clone(),
            state,
            consent_epoch,
        }
    }

    fn rendered(identity: &PaneIdentity, lines: &[&str]) -> RenderedPane {
        RenderedPane {
            identity: identity.clone(),
            viewport: lines.iter().map(|line| line.to_string()).collect(),
        }
    }

    #[test]
    fn watched_pane_output_is_appended_with_increasing_sequences() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let baseline = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["building"])],
            9,
        );
        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["building", "failed"])],
            10,
        );

        assert!(baseline.is_empty());
        assert_eq!(records.len(), 1);
        assert_eq!(records[0].read.lines[0].seq, 1);
        assert_eq!(records[0].read.lines[0].text, "failed");
        assert_eq!(records[0].read.cursor, Cursor::after(1));
    }

    #[test]
    fn first_watched_viewport_seeds_future_only_capture() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["pre-consent visible secret"])],
            10,
        );

        assert!(records.is_empty());
        assert!(engine.stats_for(&pane).is_none());
    }

    #[test]
    fn same_row_redraws_are_coalesced_until_a_new_line_appears() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));
        engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["$ "])],
            10,
        );

        let typed_t = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["$ t"])],
            11,
        );
        let typed_te = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["$ te"])],
            12,
        );
        let completed_line = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["$ test", "passed"])],
            13,
        );

        assert!(typed_t.is_empty());
        assert!(typed_te.is_empty());
        assert_eq!(completed_line.len(), 1);
        assert_eq!(completed_line[0].read.lines.len(), 1);
        assert_eq!(completed_line[0].read.lines[0].text, "passed");
    }

    #[test]
    fn same_row_status_updates_are_not_published_as_events() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));
        engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["building"])],
            10,
        );

        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["failed"])],
            11,
        );

        assert!(records.is_empty());
    }

    #[test]
    fn wrapped_prompt_redraws_are_coalesced() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));
        engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(
                &pane,
                &["/very/long/path (branch/", "name)$ ", ""],
            )],
            10,
        );

        let typed_one = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(
                &pane,
                &["/very/long/path (branch/", "name)$ T", ""],
            )],
            11,
        );
        let typed_two = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(
                &pane,
                &["/very/long/path (branch/", "name)$ Te", ""],
            )],
            12,
        );

        assert!(typed_one.is_empty());
        assert!(typed_two.is_empty());
    }

    #[test]
    fn fixed_height_scroll_with_changed_prompt_keeps_new_output_lines() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));
        engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["old1", "old2", "$ "])],
            10,
        );

        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["$ test", "out1", "out2"])],
            11,
        );

        assert_eq!(records.len(), 1);
        assert_eq!(
            records[0]
                .read
                .lines
                .iter()
                .map(|line| line.text.as_str())
                .collect::<Vec<_>>(),
            vec!["out1", "out2"]
        );
    }

    #[test]
    fn unwatched_pane_output_is_ignored() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let records = engine.capture_render_report(&[], [rendered(&pane, &["secret"])], 10);

        assert!(records.is_empty());
        assert!(engine.stats_for(&pane).is_none());
    }

    #[test]
    fn repeated_identical_viewport_is_not_republished() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let first = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["same", "viewport"])],
            10,
        );
        let second = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["same", "viewport"])],
            11,
        );

        assert!(first.is_empty());
        assert!(second.is_empty());
        assert!(engine.stats_for(&pane).is_none());
    }

    #[test]
    fn revoked_pane_stops_publishing() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let baseline = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["visible"])],
            10,
        );
        let first = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["visible", "new"])],
            11,
        );
        let second = engine.capture_render_report(
            &[watch(&pane, WatchState::Revoked)],
            [rendered(&pane, &["after revoke"])],
            12,
        );

        assert!(baseline.is_empty());
        assert_eq!(first.len(), 1);
        assert!(second.is_empty());
        assert!(engine.stats_for(&pane).is_none());
    }

    #[test]
    fn rewatch_after_revoke_seeds_new_epoch_without_revoked_output() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        engine.capture_render_report(
            &[watch_epoch(&pane, WatchState::Watched, 1)],
            [rendered(&pane, &["visible before revoke"])],
            10,
        );
        let watched = engine.capture_render_report(
            &[watch_epoch(&pane, WatchState::Watched, 1)],
            [rendered(
                &pane,
                &["visible before revoke", "shared before revoke"],
            )],
            11,
        );
        let revoked = engine.capture_render_report(
            &[watch_epoch(&pane, WatchState::Revoked, 1)],
            [rendered(
                &pane,
                &[
                    "visible before revoke",
                    "shared before revoke",
                    "secret while revoked",
                ],
            )],
            12,
        );
        let rewatch_baseline = engine.capture_render_report(
            &[watch_epoch(&pane, WatchState::Watched, 2)],
            [rendered(
                &pane,
                &[
                    "visible before revoke",
                    "shared before revoke",
                    "secret while revoked",
                ],
            )],
            13,
        );
        let after_rewatch = engine.capture_render_report(
            &[watch_epoch(&pane, WatchState::Watched, 2)],
            [rendered(
                &pane,
                &[
                    "visible before revoke",
                    "shared before revoke",
                    "secret while revoked",
                    "shared after rewatch",
                ],
            )],
            14,
        );

        assert_eq!(watched.len(), 1);
        assert!(revoked.is_empty());
        assert!(rewatch_baseline.is_empty());
        assert_eq!(after_rewatch.len(), 1);
        assert_eq!(after_rewatch[0].consent_epoch, 2);
        assert_eq!(after_rewatch[0].read.lines.len(), 1);
        assert_eq!(after_rewatch[0].read.lines[0].text, "shared after rewatch");
    }

    #[test]
    fn high_volume_output_reports_retention_limits() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(2, 80));

        engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &[])],
            9,
        );
        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["one", "two", "three"])],
            10,
        );

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].read.stats.retained_events, 2);
        assert_eq!(records[0].read.stats.dropped_events, 1);
        assert!(records[0].read.stats.truncated);
    }

    #[test]
    fn watch_state_record_publishes_consent_without_output() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let records = engine.watch_state_records(&[watch(&pane, WatchState::Watched)], 10);

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].pane, pane);
        assert_eq!(records[0].watch_state, WatchState::Watched);
        assert!(records[0].read.lines.is_empty());
        assert_eq!(records[0].read.stats.newest_seq, 0);
    }

    #[test]
    fn long_and_ansi_lines_are_normalized_and_bounded() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 5));

        engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &[])],
            9,
        );
        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["\u{1b}[31mabcdéfg\u{1b}[0m"])],
            10,
        );

        let line = &records[0].read.lines[0];
        assert_eq!(line.text, "abcd");
        assert!(line.truncated);
        assert!(!line.text.contains('\u{1b}'));
    }
}
