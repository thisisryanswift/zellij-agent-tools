use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tempfile::tempdir;
use zellij_mcp_shared::{
    BufferBounds, Cursor, OutputBuffer, PaneIdentity, PaneKind, PluginPermissionState,
    PluginStatus, WatchState,
};
use zellij_mcp_sidecar::doctor::{CheckStatus, Doctor};
use zellij_mcp_sidecar::store::{CaptureRecord, StoreReader};

#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;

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

fn record(line: &str) -> CaptureRecord {
    record_at(line, now_secs())
}

fn record_at(line: &str, captured_at: u64) -> CaptureRecord {
    let pane = PaneIdentity::new("session", 1, 7, PaneKind::Terminal, 1, "cmd:test");
    let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
    buffer.append_line(line);

    CaptureRecord {
        captured_at,
        captured_at_ms: captured_at * 1000,
        pane,
        consent_epoch: 1,
        watch_state: WatchState::Watched,
        read: buffer.read_after(Cursor::start()).unwrap(),
    }
}

fn append_record(state_dir: &std::path::Path, record: &CaptureRecord) {
    let mut file = OpenOptions::new()
        .append(true)
        .open(state_dir.join("captures.jsonl"))
        .unwrap();
    writeln!(file, "{}", serde_json::to_string(record).unwrap()).unwrap();
}

fn write_plugin_status(state_dir: &std::path::Path, updated_at_ms: u64) {
    let status = PluginStatus {
        session_id: "session".to_owned(),
        updated_at_ms,
        permission: PluginPermissionState::Granted,
        pane_count: 1,
        watched_count: 1,
    };
    std::fs::write(
        state_dir.join("plugin-status.json"),
        serde_json::to_vec(&status).unwrap(),
    )
    .unwrap();
}

#[test]
fn doctor_passes_for_private_state_with_fresh_plugin_sync() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    append_record(dir.path(), &record("build passed"));
    write_plugin_status(dir.path(), now_ms());

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Pass);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "plugin_sync" && check.status == CheckStatus::Pass));
    assert!(!serde_json::to_string(&report)
        .unwrap()
        .contains("build passed"));
}

#[test]
fn doctor_warns_when_plugin_has_not_synced_yet() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Warn);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "plugin_sync" && check.status == CheckStatus::Warn));
}

#[test]
fn doctor_fails_without_token() {
    let dir = tempdir().unwrap();
    StoreReader::new(dir.path()).init_state().unwrap();

    let report = Doctor::new(dir.path(), None).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "token_available" && check.status == CheckStatus::Fail));
}

#[test]
fn doctor_fails_for_missing_state_directory() {
    let dir = tempdir().unwrap();
    let missing = dir.path().join("missing-state");

    let report = Doctor::new(missing, Some("token".to_owned())).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "state_dir" && check.status == CheckStatus::Fail));
}

#[test]
fn doctor_fails_when_state_path_is_not_directory() {
    let dir = tempdir().unwrap();
    let state_file = dir.path().join("state-file");
    std::fs::write(&state_file, "not a directory").unwrap();

    let report = Doctor::new(state_file, Some("token".to_owned())).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "state_dir" && check.status == CheckStatus::Fail));
}

#[test]
fn doctor_fails_for_missing_captures_file() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    std::fs::remove_file(dir.path().join("captures.jsonl")).unwrap();

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "captures_file" && check.status == CheckStatus::Fail));
}

#[test]
fn doctor_fails_when_captures_path_is_not_file() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    std::fs::remove_file(dir.path().join("captures.jsonl")).unwrap();
    std::fs::create_dir(dir.path().join("captures.jsonl")).unwrap();

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "captures_file" && check.status == CheckStatus::Fail));
}

#[test]
fn doctor_fails_with_invalid_token() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    store.init_state().unwrap();
    append_record(dir.path(), &record("build passed"));
    write_plugin_status(dir.path(), now_ms());

    let report = Doctor::new(dir.path(), Some("wrong-token".to_owned())).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "plugin_sync" && check.status == CheckStatus::Fail));
}

#[test]
fn doctor_fails_for_stale_plugin_sync() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    append_record(dir.path(), &record_at("stale output", now_secs() - 60));
    write_plugin_status(dir.path(), now_ms() - 60_000);

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "plugin_sync" && check.status == CheckStatus::Fail));
    assert!(!serde_json::to_string(&report)
        .unwrap()
        .contains("stale output"));
}

#[test]
fn doctor_fails_for_malformed_capture_state() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    let mut file = OpenOptions::new()
        .append(true)
        .open(dir.path().join("captures.jsonl"))
        .unwrap();
    writeln!(file, "not json").unwrap();

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "capture_store" && check.status == CheckStatus::Fail));
}

#[cfg(unix)]
#[test]
fn doctor_fails_for_unsafe_state_permissions() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o755)).unwrap();

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "state_dir" && check.status == CheckStatus::Fail));
}

#[cfg(unix)]
#[test]
fn doctor_fails_for_unsafe_captures_file_permissions() {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    std::fs::set_permissions(
        dir.path().join("captures.jsonl"),
        std::fs::Permissions::from_mode(0o644),
    )
    .unwrap();

    let report = Doctor::new(dir.path(), Some(token)).run();

    assert_eq!(report.status, CheckStatus::Fail);
    assert!(report
        .checks
        .iter()
        .any(|check| check.name == "captures_file" && check.status == CheckStatus::Fail));
}
