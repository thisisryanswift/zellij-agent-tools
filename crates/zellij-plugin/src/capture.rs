use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use zellij_mcp_shared::{BufferBounds, BufferRead, Cursor, OutputBuffer, PaneIdentity, WatchState};

use crate::state::WatchRecord;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderedPane {
    pub identity: PaneIdentity,
    pub viewport: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureRecord {
    pub captured_at: u64,
    pub captured_at_ms: u64,
    pub pane: PaneIdentity,
    pub watch_state: WatchState,
    pub read: BufferRead,
}

#[derive(Debug, Clone)]
pub struct CaptureEngine {
    bounds: BufferBounds,
    buffers: HashMap<PaneIdentity, OutputBuffer>,
    last_viewports: HashMap<PaneIdentity, Vec<String>>,
}

impl CaptureEngine {
    pub fn new(bounds: BufferBounds) -> Self {
        Self {
            bounds,
            buffers: HashMap::new(),
            last_viewports: HashMap::new(),
        }
    }

    pub fn capture_render_report(
        &mut self,
        watches: &[WatchRecord],
        rendered_panes: impl IntoIterator<Item = RenderedPane>,
        captured_at_ms: u64,
    ) -> Vec<CaptureRecord> {
        let watch_states: HashMap<&PaneIdentity, WatchState> = watches
            .iter()
            .map(|watch| (&watch.identity, watch.state))
            .collect();
        let mut records = Vec::new();

        for rendered in rendered_panes {
            if watch_states.get(&rendered.identity) != Some(&WatchState::Watched) {
                continue;
            }

            let viewport = rendered
                .viewport
                .iter()
                .map(|line| normalize_line(line))
                .collect::<Vec<_>>();
            if self.last_viewports.get(&rendered.identity) == Some(&viewport) {
                continue;
            }
            self.last_viewports
                .insert(rendered.identity.clone(), viewport.clone());

            let buffer = self
                .buffers
                .entry(rendered.identity.clone())
                .or_insert_with(|| OutputBuffer::new(self.bounds));
            let previous_cursor = Cursor::after(buffer.stats().newest_seq);

            for line in viewport {
                buffer.append_line(line);
            }

            if let Ok(read) = buffer.read_after(previous_cursor) {
                if !read.lines.is_empty() {
                    records.push(CaptureRecord {
                        captured_at: captured_at_ms / 1000,
                        captured_at_ms,
                        pane: rendered.identity,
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
                    watch_state: watch.state,
                    read,
                }
            })
            .collect()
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
        WatchRecord {
            identity: identity.clone(),
            state,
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

        let records = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["building", "failed"])],
            10,
        );

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].read.lines[0].seq, 1);
        assert_eq!(records[0].read.lines[1].seq, 2);
        assert_eq!(records[0].read.cursor, Cursor::after(2));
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

        assert_eq!(first.len(), 1);
        assert!(second.is_empty());
        assert_eq!(engine.stats_for(&pane).unwrap().newest_seq, 2);
    }

    #[test]
    fn revoked_pane_stops_publishing() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(10, 80));

        let first = engine.capture_render_report(
            &[watch(&pane, WatchState::Watched)],
            [rendered(&pane, &["visible"])],
            10,
        );
        let second = engine.capture_render_report(
            &[watch(&pane, WatchState::Revoked)],
            [rendered(&pane, &["after revoke"])],
            11,
        );

        assert_eq!(first.len(), 1);
        assert!(second.is_empty());
        assert_eq!(engine.stats_for(&pane).unwrap().newest_seq, 1);
    }

    #[test]
    fn high_volume_output_reports_retention_limits() {
        let pane = identity(1);
        let mut engine = CaptureEngine::new(BufferBounds::new(2, 80));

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
