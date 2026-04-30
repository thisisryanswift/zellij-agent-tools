use std::fs::OpenOptions;
use std::io::Write;
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;
use tempfile::tempdir;
use zellij_mcp_shared::{
    BufferBounds, Cursor, OutputBuffer, PaneIdentity, PaneKind, PluginPermissionState,
    PluginStatus, WatchState,
};
use zellij_mcp_sidecar::store::CaptureRecord;

fn sidecar() -> &'static str {
    env!("CARGO_BIN_EXE_zellij-mcp-sidecar")
}

fn init_state() -> (tempfile::TempDir, String) {
    let dir = tempdir().unwrap();
    let output = Command::new(sidecar())
        .args(["init", dir.path().to_str().unwrap()])
        .output()
        .unwrap();
    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    let token = stdout
        .lines()
        .find_map(|line| line.strip_prefix("token "))
        .unwrap()
        .to_owned();
    (dir, token)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn identity() -> PaneIdentity {
    PaneIdentity::new("session", 1, 7, PaneKind::Terminal, 1, "cmd:test")
}

fn append_record(state_dir: &std::path::Path, line: &str) {
    let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
    buffer.append_line(line);
    let captured_at = now_secs();
    let record = CaptureRecord {
        captured_at,
        captured_at_ms: captured_at * 1000,
        pane: identity(),
        consent_epoch: 1,
        watch_state: WatchState::Watched,
        read: buffer.read_after(Cursor::start()).unwrap(),
    };
    let mut file = OpenOptions::new()
        .append(true)
        .open(state_dir.join("captures.jsonl"))
        .unwrap();
    writeln!(file, "{}", serde_json::to_string(&record).unwrap()).unwrap();
    let status = PluginStatus {
        session_id: "session".to_owned(),
        updated_at_ms: captured_at * 1000,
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
fn request_watch_uses_env_token_without_consuming_tab_id() {
    let (dir, token) = init_state();

    let output = Command::new(sidecar())
        .args([
            "request-watch",
            dir.path().to_str().unwrap(),
            "0",
            "123",
            "env-token-pane",
        ])
        .env("ZELLIJ_MCP_TOKEN", &token)
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["tab_id"], 0);
    assert_eq!(response["pane_id"], 123);
    assert_eq!(response["label"], "env-token-pane");
}

#[test]
fn request_watch_explicit_token_overrides_stale_env_token() {
    let (dir, token) = init_state();

    let output = Command::new(sidecar())
        .args([
            "request-watch",
            dir.path().to_str().unwrap(),
            token.as_str(),
            "0",
            "123",
            "explicit-token-pane",
        ])
        .env("ZELLIJ_MCP_TOKEN", "stale-token")
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["tab_id"], 0);
    assert_eq!(response["pane_id"], 123);
    assert_eq!(response["label"], "explicit-token-pane");
}

#[test]
fn explicit_token_overrides_stale_env_token_for_doctor() {
    let (dir, token) = init_state();

    let output = Command::new(sidecar())
        .args(["doctor", dir.path().to_str().unwrap(), token.as_str()])
        .env("ZELLIJ_MCP_TOKEN", "stale-token")
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["status"], "warn");
    assert!(response["checks"].as_array().unwrap().iter().any(|check| {
        check["name"] == "plugin_sync"
            && check["status"] == "warn"
            && check["message"] == "plugin has not published fresh state yet"
    }));
}

#[test]
fn doctor_uses_env_token_without_positional_token() {
    let (dir, token) = init_state();

    let output = Command::new(sidecar())
        .args(["doctor", dir.path().to_str().unwrap()])
        .env("ZELLIJ_MCP_TOKEN", token)
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["status"], "warn");
}

#[test]
fn doctor_exits_nonzero_for_failed_checks() {
    let (dir, _token) = init_state();

    let output = Command::new(sidecar())
        .args(["doctor", dir.path().to_str().unwrap()])
        .output()
        .unwrap();

    assert!(!output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["status"], "fail");
}

#[test]
fn read_uses_env_token_without_consuming_limit() {
    let (dir, token) = init_state();
    append_record(dir.path(), "first line");

    let output = Command::new(sidecar())
        .args(["read", dir.path().to_str().unwrap(), "1"])
        .env("ZELLIJ_MCP_TOKEN", token)
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("first line"));
}

#[test]
fn read_explicit_token_overrides_stale_env_token() {
    let (dir, token) = init_state();
    append_record(dir.path(), "explicit read line");

    let output = Command::new(sidecar())
        .args(["read", dir.path().to_str().unwrap(), token.as_str(), "1"])
        .env("ZELLIJ_MCP_TOKEN", "stale-token")
        .output()
        .unwrap();

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout).unwrap();
    assert_eq!(stdout.lines().count(), 1);
    assert!(stdout.contains("explicit read line"));
}

#[test]
fn read_snapshot_uses_env_token_without_consuming_pane_json() {
    let (dir, token) = init_state();
    append_record(dir.path(), "snapshot line");
    let pane_json = serde_json::to_string(&identity()).unwrap();

    let output = Command::new(sidecar())
        .args([
            "read-snapshot",
            dir.path().to_str().unwrap(),
            &pane_json,
            "1",
        ])
        .env("ZELLIJ_MCP_TOKEN", token)
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["data"]["lines"][0]["text"], "snapshot line");
}

#[test]
fn read_snapshot_explicit_token_overrides_stale_env_token() {
    let (dir, token) = init_state();
    append_record(dir.path(), "explicit snapshot line");
    let pane_json = serde_json::to_string(&identity()).unwrap();

    let output = Command::new(sidecar())
        .args([
            "read-snapshot",
            dir.path().to_str().unwrap(),
            token.as_str(),
            &pane_json,
            "1",
        ])
        .env("ZELLIJ_MCP_TOKEN", "stale-token")
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        response["data"]["lines"][0]["text"],
        "explicit snapshot line"
    );
}

#[test]
fn read_events_uses_env_token_without_consuming_pane_json() {
    let (dir, token) = init_state();
    append_record(dir.path(), "event line");
    let pane_json = serde_json::to_string(&identity()).unwrap();

    let output = Command::new(sidecar())
        .args([
            "read-events",
            dir.path().to_str().unwrap(),
            &pane_json,
            "0",
            "1",
        ])
        .env("ZELLIJ_MCP_TOKEN", token)
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["data"]["lines"][0]["text"], "event line");
}

#[test]
fn read_events_explicit_token_overrides_stale_env_token() {
    let (dir, token) = init_state();
    append_record(dir.path(), "explicit event line");
    let pane_json = serde_json::to_string(&identity()).unwrap();

    let output = Command::new(sidecar())
        .args([
            "read-events",
            dir.path().to_str().unwrap(),
            token.as_str(),
            &pane_json,
            "0",
            "1",
        ])
        .env("ZELLIJ_MCP_TOKEN", "stale-token")
        .output()
        .unwrap();

    assert!(output.status.success());
    let response: Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(response["data"]["lines"][0]["text"], "explicit event line");
}
