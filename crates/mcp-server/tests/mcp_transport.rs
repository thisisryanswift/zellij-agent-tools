use std::fs::OpenOptions;
use std::io::Write;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::{json, Value};
use tempfile::tempdir;
use zellij_mcp_shared::{
    BufferBounds, Cursor, OutputBuffer, PaneIdentity, PaneKind, PluginPermissionState,
    PluginStatus, WatchState,
};
use zellij_mcp_sidecar::mcp::McpServer;
use zellij_mcp_sidecar::store::{CaptureRecord, StoreReader};

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_secs()
}

fn identity() -> PaneIdentity {
    PaneIdentity::new("session", 1, 7, PaneKind::Terminal, 1, "cmd:test")
}

fn record(pane: PaneIdentity, state: WatchState, lines: &[&str]) -> CaptureRecord {
    let captured_at = now_secs();
    let mut buffer = OutputBuffer::new(BufferBounds::new(10, 80));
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

fn append_record(state_dir: &std::path::Path, record: &CaptureRecord) {
    let mut file = OpenOptions::new()
        .append(true)
        .open(state_dir.join("captures.jsonl"))
        .unwrap();
    writeln!(file, "{}", serde_json::to_string(record).unwrap()).unwrap();
}

fn write_plugin_status(state_dir: &std::path::Path, records: &[CaptureRecord]) {
    let status = PluginStatus {
        session_id: "session".to_owned(),
        updated_at_ms: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_millis() as u64,
        permission: PluginPermissionState::Granted,
        pane_count: records.len(),
        watched_count: records
            .iter()
            .filter(|record| record.watch_state == WatchState::Watched)
            .count(),
    };
    std::fs::write(
        state_dir.join("plugin-status.json"),
        serde_json::to_vec(&status).unwrap(),
    )
    .unwrap();
}

fn setup(records: &[CaptureRecord]) -> (tempfile::TempDir, String, McpServer) {
    let dir = tempdir().unwrap();
    let store = StoreReader::new(dir.path());
    let token = store.init_state().unwrap().expose_for_cli().to_owned();
    for record in records {
        append_record(dir.path(), record);
    }
    if !records.is_empty() {
        write_plugin_status(dir.path(), records);
    }
    let server = McpServer::new(dir.path(), Some(token.clone()));
    (dir, token, server)
}

fn request(server: &McpServer, message: Value) -> Value {
    let response = server.handle_line(&message.to_string()).unwrap();
    serde_json::from_str(&response).unwrap()
}

#[test]
fn initialize_returns_server_info_and_tools_capability() {
    let (_dir, _token, server) = setup(&[]);

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {}
        }),
    );

    assert_eq!(response["jsonrpc"], "2.0");
    assert_eq!(response["id"], 1);
    assert_eq!(
        response["result"]["serverInfo"]["name"],
        "zellij-mcp-sidecar"
    );
    assert!(response["result"]["capabilities"].get("tools").is_some());
}

#[test]
fn tools_list_includes_pane_tools_and_request_tool() {
    let (_dir, _token, server) = setup(&[]);

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list"
        }),
    );
    let tools = response["result"]["tools"].as_array().unwrap();
    let names = tools
        .iter()
        .map(|tool| tool["name"].as_str().unwrap())
        .collect::<Vec<_>>();

    assert!(names.contains(&"get_watch_status"));
    assert!(names.contains(&"list_watched_panes"));
    assert!(names.contains(&"read_pane_snapshot"));
    assert!(names.contains(&"read_pane_events"));
    assert!(names.contains(&"request_watch"));

    let snapshot_tool = tools
        .iter()
        .find(|tool| tool["name"] == "read_pane_snapshot")
        .unwrap();
    assert!(snapshot_tool["inputSchema"]["properties"]
        .get("pane_ref")
        .is_some());
    assert_eq!(
        snapshot_tool["inputSchema"]["oneOf"],
        json!([{ "required": ["pane_ref"] }, { "required": ["pane"] }])
    );

    let events_tool = tools
        .iter()
        .find(|tool| tool["name"] == "read_pane_events")
        .unwrap();
    assert_eq!(
        events_tool["inputSchema"]["oneOf"],
        json!([{ "required": ["pane_ref"] }, { "required": ["pane"] }])
    );

    let request_tool = tools
        .iter()
        .find(|tool| tool["name"] == "request_watch")
        .unwrap();
    assert_eq!(
        request_tool["inputSchema"]["oneOf"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
}

#[test]
fn tools_call_returns_structured_content_for_snapshot() {
    let pane = identity();
    let (_dir, _token, server) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["build started", "build passed"],
    )]);

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "read_pane_snapshot",
                "arguments": {
                    "pane": pane,
                    "limit": 1
                }
            }
        }),
    );

    assert_eq!(response["result"]["isError"], false);
    assert_eq!(
        response["result"]["structuredContent"]["lines"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        response["result"]["structuredContent"]["lines"][0]["text"],
        "build passed"
    );
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("build passed"));
}

#[test]
fn tools_call_can_list_then_read_snapshot_by_pane_ref() {
    let pane = identity();
    let (_dir, _token, server) = setup(&[record(
        pane,
        WatchState::Watched,
        &["build started", "build passed"],
    )]);

    let list_response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 30,
            "method": "tools/call",
            "params": { "name": "list_watched_panes", "arguments": {} }
        }),
    );
    let pane_ref = list_response["result"]["structuredContent"]["panes"][0]["pane_ref"]
        .as_str()
        .unwrap();
    assert!(list_response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains(pane_ref));

    let read_response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 31,
            "method": "tools/call",
            "params": {
                "name": "read_pane_snapshot",
                "arguments": {
                    "pane_ref": pane_ref,
                    "limit": 1
                }
            }
        }),
    );

    assert_eq!(read_response["result"]["isError"], false);
    assert_eq!(
        read_response["result"]["structuredContent"]["lines"][0]["text"],
        "build passed"
    );
}

#[test]
fn tools_call_can_read_events_by_pane_ref() {
    let pane = identity();
    let (_dir, _token, server) = setup(&[record(
        pane,
        WatchState::Watched,
        &["build started", "build passed"],
    )]);

    let list_response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 32,
            "method": "tools/call",
            "params": { "name": "list_watched_panes", "arguments": {} }
        }),
    );
    let pane_ref = list_response["result"]["structuredContent"]["panes"][0]["pane_ref"]
        .as_str()
        .unwrap();

    let read_response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 33,
            "method": "tools/call",
            "params": {
                "name": "read_pane_events",
                "arguments": {
                    "pane_ref": pane_ref,
                    "after_seq": 1,
                    "limit": 10
                }
            }
        }),
    );

    assert_eq!(read_response["result"]["isError"], false);
    assert_eq!(
        read_response["result"]["structuredContent"]["lines"][0]["text"],
        "build passed"
    );
}

#[test]
fn read_tools_reject_ambiguous_pane_selectors() {
    let pane = identity();
    let (_dir, _token, server) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["build started", "build passed"],
    )]);

    let list_response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 34,
            "method": "tools/call",
            "params": { "name": "list_watched_panes", "arguments": {} }
        }),
    );
    let pane_ref = list_response["result"]["structuredContent"]["panes"][0]["pane_ref"]
        .as_str()
        .unwrap();

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 35,
            "method": "tools/call",
            "params": {
                "name": "read_pane_snapshot",
                "arguments": {
                    "pane_ref": pane_ref,
                    "pane": pane,
                    "limit": 1
                }
            }
        }),
    );

    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("provide either pane_ref or pane, not both"));
}

#[test]
fn request_watch_tool_writes_pending_request() {
    let (dir, _token, server) = setup(&[]);

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": {
                "name": "request_watch",
                "arguments": {
                    "tab_id": 1,
                    "pane_id": 7,
                    "requester": "OpenCode",
                    "label": "build pane"
                }
            }
        }),
    );

    assert_eq!(response["result"]["structuredContent"]["tab_id"], 1);
    assert_eq!(response["result"]["structuredContent"]["pane_id"], 7);
    assert_eq!(
        response["result"]["structuredContent"]["requester"],
        "OpenCode"
    );
    assert!(dir.path().join("watch-request.json").exists());
}

#[test]
fn request_watch_tool_can_request_user_pane_selection() {
    let (dir, _token, server) = setup(&[]);

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 40,
            "method": "tools/call",
            "params": {
                "name": "request_watch",
                "arguments": { "label": "choose the build pane" }
            }
        }),
    );

    assert_eq!(
        response["result"]["structuredContent"]["tab_id"],
        Value::Null
    );
    assert_eq!(
        response["result"]["structuredContent"]["pane_id"],
        Value::Null
    );
    assert_eq!(
        response["result"]["structuredContent"]["requester"],
        "local MCP client"
    );
    assert!(dir.path().join("watch-request.json").exists());
}

#[test]
fn request_watch_tool_rejects_replacing_pending_request() {
    let (dir, _token, server) = setup(&[]);
    let first = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 42,
            "method": "tools/call",
            "params": {
                "name": "request_watch",
                "arguments": { "tab_id": 1, "pane_id": 7, "label": "first" }
            }
        }),
    );
    let second = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 43,
            "method": "tools/call",
            "params": {
                "name": "request_watch",
                "arguments": { "tab_id": 1, "pane_id": 8, "label": "second" }
            }
        }),
    );

    assert_eq!(first["result"]["isError"], false);
    assert_eq!(second["result"]["isError"], true);
    assert!(second["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("watch request already pending"));
    let data = std::fs::read_to_string(dir.path().join("watch-request.json")).unwrap();
    assert!(data.contains("first"));
    assert!(!data.contains("second"));
}

#[test]
fn request_watch_tool_rejects_partial_known_pane_target() {
    let (_dir, _token, server) = setup(&[]);

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 41,
            "method": "tools/call",
            "params": {
                "name": "request_watch",
                "arguments": { "tab_id": 1, "label": "incomplete target" }
            }
        }),
    );

    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("tab_id and pane_id must be provided together"));
}

#[test]
fn tool_errors_are_json_rpc_errors_without_pane_content() {
    let pane = identity();
    let (_dir, _token, server) = setup(&[record(
        pane.clone(),
        WatchState::Watched,
        &["secret terminal output"],
    )]);
    let mut wrong_pane = pane.clone();
    wrong_pane.fingerprint = "different".to_owned();

    let response = request(
        &server,
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "tools/call",
            "params": {
                "name": "read_pane_snapshot",
                "arguments": { "pane": wrong_pane }
            }
        }),
    );

    assert_eq!(response["result"]["isError"], true);
    assert!(response["result"]
        .to_string()
        .contains("PaneIdentityMismatch"));
    assert!(!response.to_string().contains("secret terminal output"));
}

#[test]
fn notifications_do_not_emit_responses() {
    let (_dir, _token, server) = setup(&[]);

    let response = server.handle_line(
        &json!({
            "jsonrpc": "2.0",
            "method": "notifications/initialized"
        })
        .to_string(),
    );

    assert!(response.is_none());
}
