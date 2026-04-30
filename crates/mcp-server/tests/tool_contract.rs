use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tempfile::tempdir;
use zellij_mcp_shared::{
    BufferBounds, Cursor, OutputBuffer, PaneIdentity, PaneKind, PluginPermissionState,
    PluginStatus, WatchRequestState, WatchState,
};
use zellij_mcp_sidecar::store::{CaptureRecord, StoreReader};
use zellij_mcp_sidecar::tools::{ToolError, ToolService};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis() as u64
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
        consent_epoch: 1,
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

fn record_with_epoch(
    pane: PaneIdentity,
    state: WatchState,
    lines: &[&str],
    consent_epoch: u64,
) -> CaptureRecord {
    let mut record = record(pane, state, lines);
    record.consent_epoch = consent_epoch;
    record
}

fn truncated_record(pane: PaneIdentity, state: WatchState, lines: &[&str]) -> CaptureRecord {
    let captured_at = now_secs();
    let mut buffer = OutputBuffer::new(BufferBounds::new(2, 80));
    for line in lines {
        buffer.append_line(*line);
    }

    CaptureRecord {
        captured_at,
        captured_at_ms: captured_at * 1000,
        pane,
        consent_epoch: 1,
        watch_state: state,
        read: buffer.read_after(Cursor::start()).unwrap(),
    }
}

fn incremental_records(pane: PaneIdentity, lines: &[&str]) -> Vec<CaptureRecord> {
    let captured_at = now_secs();
    let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
    let mut cursor = Cursor::start();
    let mut records = Vec::new();
    for (index, line) in lines.iter().enumerate() {
        buffer.append_line(*line);
        let read = buffer.read_after(cursor).unwrap();
        cursor = read.cursor;
        records.push(CaptureRecord {
            captured_at,
            captured_at_ms: captured_at * 1000 + index as u64,
            pane: pane.clone(),
            consent_epoch: 1,
            watch_state: WatchState::Watched,
            read,
        });
    }
    records
}

fn append_record(state_dir: &std::path::Path, record: &CaptureRecord) {
    let mut file = OpenOptions::new()
        .append(true)
        .open(state_dir.join("captures.jsonl"))
        .unwrap();
    writeln!(file, "{}", serde_json::to_string(record).unwrap()).unwrap();
}

fn write_plugin_status(
    state_dir: &std::path::Path,
    permission: PluginPermissionState,
    pane_count: usize,
    watched_count: usize,
) {
    write_plugin_status_at(state_dir, permission, pane_count, watched_count, now_ms());
}

fn write_plugin_status_at(
    state_dir: &std::path::Path,
    permission: PluginPermissionState,
    pane_count: usize,
    watched_count: usize,
    updated_at_ms: u64,
) {
    let status = PluginStatus {
        session_id: "session".to_owned(),
        updated_at_ms,
        permission,
        pane_count,
        watched_count,
    };
    std::fs::write(
        state_dir.join("plugin-status.json"),
        serde_json::to_vec(&status).unwrap(),
    )
    .unwrap();
}

fn setup(records: &[CaptureRecord]) -> (tempfile::TempDir, String, ToolService) {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    for record in records {
        append_record(dir.path(), record);
    }
    if !records.is_empty() {
        write_plugin_status(
            dir.path(),
            PluginPermissionState::Granted,
            records.len(),
            records
                .iter()
                .filter(|record| record.watch_state == WatchState::Watched)
                .count(),
        );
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
    assert!(output.data.panes[0].pane_ref.starts_with("pane-"));
    assert!(output.content.contains("1 watched"));
    assert!(output.content.contains("pane_ref:"));
    assert!(output.content.contains(&output.data.panes[0].pane_ref));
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
fn read_snapshot_aggregates_retained_lines_across_capture_records() {
    let pane = identity(7, "cmd:test");
    let records = incremental_records(pane.clone(), &["one", "two"]);
    let (_dir, token, service) = setup(&records);

    let output = service.read_pane_snapshot(Some(&token), &pane, 10).unwrap();

    assert_eq!(
        output
            .data
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        vec!["one", "two"]
    );
    assert_eq!(output.data.cursor, Cursor::after(2));
}

#[test]
fn read_snapshot_accepts_pane_ref_from_list_watched_panes() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) =
        setup(&[record(pane, WatchState::Watched, &["one", "two", "three"])]);
    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let pane_ref = watched.data.panes[0].pane_ref.clone();

    let output = service
        .read_pane_snapshot_by_ref(Some(&token), &pane_ref, 2)
        .unwrap();

    assert_eq!(
        output
            .data
            .lines
            .iter()
            .map(|line| line.text.as_str())
            .collect::<Vec<_>>(),
        vec!["two", "three"]
    );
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
fn fresh_plugin_status_with_zero_watches_hides_old_capture_records() {
    let pane = identity(7, "cmd:test");
    let (dir, token, service) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["old output before restart"],
    )]);
    write_plugin_status(dir.path(), PluginPermissionState::Granted, 1, 0);

    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let error = service
        .read_pane_snapshot(Some(&token), &pane, 10)
        .unwrap_err();

    assert!(watched.data.panes.is_empty());
    assert_eq!(error, ToolError::PaneNotSelected);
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
fn revoked_last_watched_pane_still_reports_permission_revoked() {
    let pane = identity(7, "cmd:test");
    let (dir, token, service) = setup(&[
        record(pane.clone(), WatchState::Watched, &["before revoke"]),
        record(pane.clone(), WatchState::Revoked, &[]),
    ]);
    write_plugin_status(dir.path(), PluginPermissionState::Granted, 1, 0);

    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let error = service
        .read_pane_snapshot(Some(&token), &pane, 10)
        .unwrap_err();

    assert!(watched.data.panes.is_empty());
    assert_eq!(error, ToolError::PermissionRevoked);
}

#[test]
fn hidden_plugin_stale_status_still_allows_consented_reads() {
    let pane = identity(7, "cmd:test");
    let (dir, token, service) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["hidden plugin output"],
    )]);
    write_plugin_status_at(
        dir.path(),
        PluginPermissionState::Granted,
        1,
        1,
        now_ms() - 60_000,
    );

    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let output = service.read_pane_snapshot(Some(&token), &pane, 10).unwrap();

    assert_eq!(watched.data.panes.len(), 1);
    assert_eq!(output.data.lines[0].text, "hidden plugin output");
}

#[test]
fn fresh_watch_heartbeat_does_not_replay_previous_epoch_output() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[
        record_with_epoch(pane.clone(), WatchState::Watched, &["old output"], 1),
        record_with_epoch(pane.clone(), WatchState::Revoked, &[], 1),
        record_with_epoch(pane.clone(), WatchState::Watched, &[], 2),
    ]);

    let output = service.read_pane_snapshot(Some(&token), &pane, 10).unwrap();

    assert!(output.data.lines.is_empty());
    assert_eq!(output.data.consent_epoch, 2);
    assert_eq!(output.content, "no new pane output");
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
fn read_events_accepts_pane_ref_from_list_watched_panes() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) =
        setup(&[record(pane, WatchState::Watched, &["one", "two", "three"])]);
    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let pane_ref = watched.data.panes[0].pane_ref.clone();

    let output = service
        .read_pane_events_by_ref(Some(&token), &pane_ref, Cursor::after(2), 10)
        .unwrap();

    assert_eq!(output.data.lines.len(), 1);
    assert_eq!(output.data.lines[0].text, "three");
}

#[test]
fn read_events_do_not_cross_consent_epochs() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[
        record_with_epoch(pane.clone(), WatchState::Watched, &["old output"], 1),
        record_with_epoch(pane.clone(), WatchState::Revoked, &[], 1),
        record_with_epoch(pane.clone(), WatchState::Watched, &["new output"], 2),
    ]);

    let output = service
        .read_pane_events(Some(&token), &pane, Cursor::start(), 10)
        .unwrap();

    assert_eq!(output.data.lines.len(), 1);
    assert_eq!(output.data.lines[0].text, "new output");
    assert_eq!(output.data.consent_epoch, 2);
}

#[test]
fn read_events_rejects_cursor_from_previous_consent_epoch() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[
        record_with_epoch(pane.clone(), WatchState::Watched, &["old output"], 1),
        record_with_epoch(pane.clone(), WatchState::Revoked, &[], 1),
        record_with_epoch(pane.clone(), WatchState::Watched, &["new output"], 2),
    ]);

    let error = service
        .read_pane_events(Some(&token), &pane, Cursor::after(100), 10)
        .unwrap_err();

    assert_eq!(
        error,
        ToolError::StaleCursor {
            oldest_seq: 1,
            newest_seq: 1,
        }
    );
}

#[test]
fn read_events_reports_stale_cursor_when_output_was_dropped() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[truncated_record(
        pane.clone(),
        WatchState::Watched,
        &["one", "two", "three"],
    )]);

    let error = service
        .read_pane_events(Some(&token), &pane, Cursor::after(1), 10)
        .unwrap_err();

    assert_eq!(
        error,
        ToolError::StaleCursor {
            oldest_seq: 2,
            newest_seq: 3,
        }
    );
}

#[test]
fn read_events_with_zero_limit_returns_no_lines() {
    let pane = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["one", "two", "three"],
    )]);

    let output = service
        .read_pane_events(Some(&token), &pane, Cursor::after(0), 0)
        .unwrap();

    assert!(output.data.lines.is_empty());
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
fn unknown_pane_ref_returns_clear_error() {
    let watched = identity(7, "cmd:test");
    let (_dir, token, service) = setup(&[record(watched, WatchState::Watched, &["ok"])]);

    let error = service
        .read_pane_snapshot_by_ref(Some(&token), "pane-unknown", 10)
        .unwrap_err();

    assert_eq!(error, ToolError::PaneNotSelected);
}

#[test]
fn revoked_pane_ref_returns_permission_revoked() {
    let pane = identity(7, "cmd:test");
    let (dir, token, service) = setup(&[record(pane.clone(), WatchState::Watched, &["ok"])]);
    let pane_ref = service.list_watched_panes(Some(&token)).unwrap().data.panes[0]
        .pane_ref
        .clone();
    append_record(dir.path(), &record(pane, WatchState::Revoked, &[]));
    let service = ToolService::new(StoreReader::new(dir.path()));
    let watched = service.list_watched_panes(Some(&token)).unwrap();
    assert!(watched.data.panes.is_empty());

    let error = service
        .read_pane_snapshot_by_ref(Some(&token), &pane_ref, 10)
        .unwrap_err();

    assert_eq!(error, ToolError::PermissionRevoked);
}

#[test]
fn pane_ref_preserves_pane_kind_identity() {
    let terminal = PaneIdentity::new("session", 1, 7, PaneKind::Terminal, 1, "cmd:test");
    let plugin = PaneIdentity::new("session", 1, 7, PaneKind::Plugin, 1, "cmd:test");
    let (_dir, token, service) = setup(&[
        record(terminal.clone(), WatchState::Watched, &["terminal output"]),
        record(plugin, WatchState::Watched, &["plugin output"]),
    ]);

    let watched = service.list_watched_panes(Some(&token)).unwrap();
    let pane_refs = watched
        .data
        .panes
        .iter()
        .map(|pane| pane.pane_ref.as_str())
        .collect::<Vec<_>>();

    assert_eq!(pane_refs.len(), 2);
    assert_ne!(pane_refs[0], pane_refs[1]);
    let terminal_ref = watched
        .data
        .panes
        .iter()
        .find(|pane| pane.pane == terminal)
        .unwrap()
        .pane_ref
        .clone();
    let output = service
        .read_pane_snapshot_by_ref(Some(&token), &terminal_ref, 10)
        .unwrap();

    assert_eq!(output.data.lines[0].text, "terminal output");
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
fn watch_status_reports_live_plugin_with_zero_watched_panes() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    write_plugin_status(dir.path(), PluginPermissionState::Granted, 2, 0);
    let service = ToolService::new(StoreReader::new(dir.path()));

    let output = service.get_watch_status(Some(&token)).unwrap();

    assert!(output.data.fresh);
    assert_eq!(output.data.permission, PluginPermissionState::Granted);
    assert_eq!(output.data.pane_count, 2);
    assert_eq!(output.data.watched_count, 0);
    assert_eq!(output.data.record_count, 0);
    assert!(output.content.contains("0 watched pane"));
}

#[test]
fn request_status_reports_no_request_when_missing() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    let service = ToolService::new(StoreReader::new(dir.path()));

    let output = service.get_watch_request_status(Some(&token)).unwrap();

    assert_eq!(output.data.state, WatchRequestState::NoRequest);
    assert_eq!(output.data.message, "no active watch request");
    assert!(output.content.contains("NoRequest"));
}

#[test]
fn request_status_reports_pending_watch_request() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    store
        .write_watch_request(
            Some(&token),
            Some(1),
            Some(7),
            "build pane".to_owned(),
            Some("OpenCode".to_owned()),
        )
        .unwrap();
    let service = ToolService::new(StoreReader::new(dir.path()));

    let output = service.get_watch_request_status(Some(&token)).unwrap();

    assert_eq!(output.data.tab_id, Some(1));
    assert_eq!(output.data.pane_id, Some(7));
    assert_eq!(output.data.requester, "OpenCode");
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
