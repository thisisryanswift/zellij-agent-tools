use std::fs::OpenOptions;
use std::io::{self, Write};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tempfile::tempdir;
use zellij_mcp_shared::{
    BufferBounds, OutputBuffer, PaneIdentity, PaneKind, WatchRequestState, WatchState,
};
use zellij_mcp_sidecar::store::{CaptureRecord, StoreReader};

#[cfg(unix)]
use std::os::unix::fs::{MetadataExt, PermissionsExt};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn record(captured_at: u64) -> CaptureRecord {
    let pane = PaneIdentity::new("session", 1, 7, PaneKind::Terminal, 1, "cmd:test");
    let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
    buffer.append_line("build failed");
    let read = buffer
        .read_after(zellij_mcp_shared::Cursor::start())
        .unwrap();

    CaptureRecord {
        captured_at,
        captured_at_ms: captured_at * 1000,
        pane,
        consent_epoch: 1,
        watch_state: WatchState::Watched,
        read,
    }
}

fn append_record(state_dir: &std::path::Path, record: &CaptureRecord) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .append(true)
        .open(state_dir.join("captures.jsonl"))?;
    writeln!(file, "{}", serde_json::to_string(record).unwrap())
}

#[test]
fn authenticated_sidecar_reads_current_plugin_state() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();
    append_record(dir.path(), &record(now_secs())).unwrap();

    let records = store.read_recent(Some(token.expose_for_cli()), 10).unwrap();

    assert_eq!(records.len(), 1);
    assert_eq!(records[0].read.lines[0].text, "build failed");
}

#[test]
fn no_plugin_sync_returns_consent_unavailable() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();

    let error = store
        .read_recent(Some(token.expose_for_cli()), 10)
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::UnexpectedEof);
}

#[test]
fn missing_or_invalid_token_is_rejected() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();
    append_record(dir.path(), &record(now_secs())).unwrap();

    let missing = store.read_recent(None, 10).unwrap_err();
    let invalid = store.read_recent(Some("wrong-token"), 10).unwrap_err();
    let valid = store.read_recent(Some(token.expose_for_cli()), 10).unwrap();

    assert_eq!(missing.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(invalid.kind(), io::ErrorKind::PermissionDenied);
    assert_eq!(valid.len(), 1);
}

#[test]
fn old_capture_records_remain_readable_when_plugin_status_is_fresh() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();
    append_record(dir.path(), &record(now_secs() - 60)).unwrap();

    let restarted_store = StoreReader::new(dir.path());
    let records = restarted_store
        .read_recent(Some(token.expose_for_cli()), 10)
        .unwrap();

    assert_eq!(records.len(), 1);
}

#[test]
fn desynchronized_or_malformed_state_fails_closed() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();
    let mut file = OpenOptions::new()
        .append(true)
        .open(dir.path().join("captures.jsonl"))
        .unwrap();
    writeln!(file, "not json").unwrap();

    let error = store
        .read_recent(Some(token.expose_for_cli()), 10)
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[test]
fn future_timestamp_fails_closed() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();
    append_record(dir.path(), &record(now_secs() + 60)).unwrap();

    let error = store
        .read_recent(Some(token.expose_for_cli()), 10)
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::InvalidData);
}

#[cfg(unix)]
#[test]
fn state_and_token_files_are_user_only() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    store.init_state().unwrap();

    let state_mode = std::fs::metadata(dir.path()).unwrap().mode() & 0o777;
    let captures_mode = std::fs::metadata(dir.path().join("captures.jsonl"))
        .unwrap()
        .mode()
        & 0o777;
    let plugin_status_mode = std::fs::metadata(dir.path().join("plugin-status.json"))
        .unwrap()
        .mode()
        & 0o777;
    let token_mode = std::fs::metadata(dir.path().join("session.token"))
        .unwrap()
        .mode()
        & 0o777;

    assert_eq!(state_mode, 0o700);
    assert_eq!(captures_mode, 0o600);
    assert_eq!(plugin_status_mode, 0o600);
    assert_eq!(token_mode, 0o600);
}

#[test]
fn watch_request_writes_pending_status() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();

    let request = store
        .write_watch_request(
            Some(token.expose_for_cli()),
            Some(1),
            Some(7),
            "build pane".to_owned(),
            Some("OpenCode".to_owned()),
        )
        .unwrap();
    let status = store
        .read_watch_request_status(Some(token.expose_for_cli()))
        .unwrap();

    assert_eq!(status.request_id, request.request_id);
    assert_eq!(status.tab_id, Some(1));
    assert_eq!(status.pane_id, Some(7));
    assert_eq!(status.requester, "OpenCode");
    assert_eq!(status.label, "build pane");
    assert_eq!(status.state, WatchRequestState::Pending);
}

#[test]
fn pending_watch_request_cannot_be_overwritten() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();

    let first = store
        .write_watch_request(
            Some(token.expose_for_cli()),
            Some(1),
            Some(7),
            "first request".to_owned(),
            Some("OpenCode".to_owned()),
        )
        .unwrap();
    let error = store
        .write_watch_request(
            Some(token.expose_for_cli()),
            Some(1),
            Some(8),
            "second request".to_owned(),
            Some("OtherAgent".to_owned()),
        )
        .unwrap_err();
    let status = store
        .read_watch_request_status(Some(token.expose_for_cli()))
        .unwrap();

    assert_eq!(error.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(status.request_id, first.request_id);
    assert_eq!(status.pane_id, Some(7));
    assert_eq!(status.requester, "OpenCode");
    assert_eq!(status.label, "first request");
}

#[test]
fn watch_request_defaults_requester() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();

    let request = store
        .write_watch_request(
            Some(token.expose_for_cli()),
            None,
            None,
            "choose pane".to_owned(),
            None,
        )
        .unwrap();
    let status = store
        .read_watch_request_status(Some(token.expose_for_cli()))
        .unwrap();

    assert_eq!(request.requester, "local MCP client");
    assert_eq!(status.requester, "local MCP client");
}

#[cfg(unix)]
#[test]
fn watch_request_status_file_is_user_only() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();

    store
        .write_watch_request(
            Some(token.expose_for_cli()),
            Some(1),
            Some(7),
            "build pane".to_owned(),
            None,
        )
        .unwrap();

    let status_mode = std::fs::metadata(dir.path().join("watch-request-status.json"))
        .unwrap()
        .mode()
        & 0o777;

    assert_eq!(status_mode, 0o600);
}

#[cfg(unix)]
#[test]
fn unsafe_state_permissions_fail_closed() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap();
    append_record(dir.path(), &record(now_secs())).unwrap();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();

    let error = store
        .read_recent(Some(token.expose_for_cli()), 10)
        .unwrap_err();

    assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
}
