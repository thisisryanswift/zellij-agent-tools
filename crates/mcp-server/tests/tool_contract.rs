use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tempfile::tempdir;
use zellij_mcp_shared::{
    BufferBounds, Cursor, OutputBuffer, PaneIdentity, PaneKind, WatchRequestState, WatchState,
};
use zellij_mcp_sidecar::store::{CaptureRecord, StoreReader};
use zellij_mcp_sidecar::tools::{ToolError, ToolService};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn identity(pane_id: u32, fingerprint: &str) -> PaneIdentity {
    PaneIdentity::new("session", 1, pane_id, PaneKind::Terminal, 1, fingerprint)
}

fn record(pane: PaneIdentity, state: WatchState, lines: &[&str]) -> CaptureRecord {
    let captured_at = now_secs();
    let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
    for line in lines {
        buffer.append_line(*line);
    }
    let read = buffer.read_after(Cursor::start()).unwrap();

    CaptureRecord {
        captured_at,
        captured_at_ms: captured_at * 1000,
        pane,
        watch_state: state,
        read,
    }
}

fn record_at(
    pane: PaneIdentity,
    state: WatchState,
    lines: &[&str],
    captured_at: u64,
) -> CaptureRecord {
    let mut record = record(pane, state, lines);
    record.captured_at = captured_at;
    record.captured_at_ms = captured_at * 1000;
    record
}

fn append_record(state_dir: &std::path::Path, record: &CaptureRecord) {
    let mut file = OpenOptions::new()
        .append(true)
        .open(state_dir.join("captures.jsonl"))
        .unwrap();
    writeln!(file, "{}", serde_json::to_string(record).unwrap()).unwrap();
}

fn setup(records: &[CaptureRecord]) -> (tempfile::TempDir, String, ToolService) {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    for record in records {
        append_record(dir.path(), record);
    }
    let service = ToolService::new(StoreReader::new(dir.path()));
    (dir, token, service)
}

#[test]
fn list_watched_panes_returns_selected_panes() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(pane.clone(), WatchState::Watched, &["ok"])]);

    let output = service.list_watched_panes(Some(&token)).unwrap();

    assert_eq!(output.data.panes.len(), 1);
    assert_eq!(output.data.panes[0].pane, pane);
    assert!(output.content.contains("1 watched"));
}

#[test]
fn read_snapshot_returns_bounded_latest_output_for_watched_pane() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["one", "two", "three"],
    )]);

    let output = service.read_pane_snapshot(Some(&token), &pane, 2).unwrap();

    assert_eq!(
        output
            .data
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        vec!["two", "three"]
    );
    assert_eq!(output.data.cursor, Cursor::after(3));
}

#[test]
fn approved_pane_with_no_output_is_listed_and_readable() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(pane.clone(), WatchState::Watched, &[])]);

    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let output = service.read_pane_snapshot(Some(&token), &pane, 10).unwrap();

    assert_eq!(watched.data.panes.len(), 1);
    assert_eq!(watched.data.panes[0].pane, pane);
    assert!(output.data.lines.is_empty());
    assert_eq!(output.content, "no new pane output");
}

#[test]
fn fresh_watch_heartbeat_does_not_hide_previous_output() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[
        record_at(
            pane.clone(),
            WatchState::Watched,
            &["previous output"],
            now_secs() - 5,
        ),
        record(pane.clone(), WatchState::Watched, &[]),
    ]);

    let output = service.read_pane_snapshot(Some(&token), &pane, 10).unwrap();

    assert_eq!(output.data.lines.len(), 1);
    assert_eq!(output.data.lines[0].text, "previous output");
}

#[test]
fn read_events_with_cursor_avoids_duplicate_output() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["one", "two", "three"],
    )]);

    let output = service
        .read_pane_events(Some(&token), &pane, Cursor::after(2), 10)
        .unwrap();

    assert_eq!(output.data.lines.len(), 1);
    assert_eq!(output.data.lines[0].text, "three");
}

#[test]
fn reading_unwatched_pane_returns_clear_error() {
    let watched = identity(7, "cmd:test");
    let unwatched = identity(8, "cmd:other");
    let (_dir, token, service) = setup(&[record(watched, WatchState::Watched, &["ok"])]);

    let error = service
        .read_pane_snapshot(Some(&token), &unwatched, 10)
        .unwrap_err();

    assert_eq!(error, ToolError::PaneNotSelected);
}

#[test]
fn identity_mismatch_returns_clear_error() {
    let watched = identity(7, "cmd:test");
    let reused = identity(7, "cmd:other");
    let (_dir, token, service) = setup(&[record(watched, WatchState::Watched, &["ok"])]);

    let error = service
        .read_pane_snapshot(Some(&token), &reused, 10)
        .unwrap_err();

    assert_eq!(error, ToolError::PaneIdentityMismatch);
}

#[test]
fn revoked_pane_returns_permission_revoked() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[
        record(pane.clone(), WatchState::Watched, &["ok"]),
        record(pane.clone(), WatchState::Revoked, &[]),
    ]);

    let error = service
        .read_pane_snapshot(Some(&token), &pane, 10)
        .unwrap_err();

    assert_eq!(error, ToolError::PermissionRevoked);
}

#[test]
fn over_limit_reads_return_bounds_error() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(pane.clone(), WatchState::Watched, &["ok"])]);

    let error = service
        .read_pane_snapshot(Some(&token), &pane, 201)
        .unwrap_err();

    assert_eq!(
        error,
        ToolError::BoundsExceeded {
            max_lines: 200,
            requested: 201,
        }
    );
}

#[test]
fn startup_without_plugin_sync_exposes_no_panes_or_content() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    let service = ToolService::new(StoreReader::new(dir.path()));

    let status = service.get_watch_status(Some(&token)).unwrap_err();
    let list = service.list_watched_panes(Some(&token)).unwrap_err();

    assert_eq!(status, ToolError::CaptureUnavailable);
    assert_eq!(list, ToolError::CaptureUnavailable);
}

#[test]
fn request_status_reports_pending_watch_request() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    store
        .write_watch_request(Some(&token), 1, 7, "build pane".to_owned())
        .unwrap();
    let service = ToolService::new(StoreReader::new(dir.path()));

    let output = service.get_watch_request_status(Some(&token)).unwrap();

    assert_eq!(output.data.tab_id, 1);
    assert_eq!(output.data.pane_id, 7);
    assert_eq!(output.data.label, "build pane");
    assert_eq!(output.data.state, WatchRequestState::Pending);
    assert!(output.content.contains("Pending"));
}

#[test]
fn pane_a_selection_does_not_expose_pane_b() {
    let pane_a = identity(7, "cmd:a");
    let pane_b = identity(8, "cmd:b");
    let (_dir, token, service) = setup(&[record(
        pane_a.clone(),
        WatchState::Watched,
        &["pane a output"],
    )]);

    let pane_a_output = service
        .read_pane_snapshot(Some(&token), &pane_a, 10)
        .unwrap();
    let pane_b_error = service
        .read_pane_snapshot(Some(&token), &pane_b, 10)
        .unwrap_err();

    assert_eq!(pane_a_output.data.lines[0].text, "pane a output");
    assert_eq!(pane_b_error, ToolError::PaneNotSelected);
}

#[test]
fn tool_errors_do_not_include_captured_pane_content() {
    let watched = identity(7, "cmd:test");
    let reused = identity(7, "cmd:other");
    let (_dir, token, service) = setup(&[record(
        watched,
        WatchState::Watched,
        &["super secret build output"],
    )]);

    let error = service
        .read_pane_snapshot(Some(&token), &reused, 10)
        .unwrap_err();

    assert!(!format!("{error:?}").contains("super secret"));
}
