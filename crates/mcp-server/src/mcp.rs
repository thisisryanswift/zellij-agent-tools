use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use serde_json::{json, Value};
use zellij_mcp_shared::{Cursor, PaneIdentity};

use crate::store::StoreReader;
use crate::tools::{ToolError, ToolService};

const PROTOCOL_VERSION: &str = "2024-11-05";

#[derive(Debug, Clone)]
pub struct McpServer {
    state_dir: PathBuf,
    token: Option<String>,
}

impl McpServer {
    pub fn new(state_dir: impl Into<PathBuf>, token: Option<String>) -> Self {
        Self {
            state_dir: state_dir.into(),
            token,
        }
    }

    pub fn serve(&self, input: impl BufRead, mut output: impl Write) -> io::Result<()> {
        for line in input.lines() {
            let line = line?;
            if line.trim().is_empty() {
                continue;
            }

            let response = self.handle_line(&line);
            if let Some(response) = response {
                writeln!(output, "{response}")?;
                output.flush()?;
            }
        }

        Ok(())
    }

    pub fn handle_line(&self, line: &str) -> Option<String> {
        let request = match serde_json::from_str::<Value>(line) {
            Ok(request) => request,
            Err(error) => {
                return Some(
                    error_response(Value::Null, -32700, "Parse error", error.to_string())
                        .to_string(),
                )
            }
        };

        self.handle_message(request)
            .map(|response| response.to_string())
    }

    fn handle_message(&self, request: Value) -> Option<Value> {
        let id = request.get("id").cloned();
        let method = request.get("method").and_then(Value::as_str);
        let params = request.get("params").cloned().unwrap_or(Value::Null);

        let Some(method) = method else {
            return id.map(|id| error_response(id, -32600, "Invalid Request", "missing method"));
        };

        match method {
            "notifications/initialized" => None,
            "initialize" => id.map(|id| ok_response(id, initialize_result())),
            "tools/list" => id.map(|id| ok_response(id, tools_list_result())),
            "tools/call" => id.map(|id| match self.call_tool(params) {
                Ok(result) => ok_response(id, result),
                Err(error) => ok_response(id, mcp_tool_error(error)),
            }),
            _ => id.map(|id| error_response(id, -32601, "Method not found", method)),
        }
    }

    fn call_tool(&self, params: Value) -> Result<Value, String> {
        let name = params
            .get("name")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing tool name".to_owned())?;
        let arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let service = ToolService::new(StoreReader::new(&self.state_dir));
        let token = self.token.as_deref();

        match name {
            "get_watch_status" => tool_result(service.get_watch_status(token)),
            "get_watch_request_status" => tool_result(service.get_watch_request_status(token)),
            "list_watched_panes" => tool_result(service.list_watched_panes(token)),
            "read_pane_snapshot" => {
                let limit = optional_usize_arg(&arguments, "limit", 20)?;
                if let Some(pane_ref) = optional_string_arg(&arguments, "pane_ref")? {
                    if arguments.get("pane").is_some() {
                        return Err("provide either pane_ref or pane, not both".to_owned());
                    }
                    tool_result(service.read_pane_snapshot_by_ref(token, &pane_ref, limit))
                } else {
                    let pane = pane_arg(&arguments)?;
                    tool_result(service.read_pane_snapshot(token, &pane, limit))
                }
            }
            "read_pane_events" => {
                let after_seq = optional_u64_arg(&arguments, "after_seq", 0)?;
                let limit = optional_usize_arg(&arguments, "limit", 20)?;
                if let Some(pane_ref) = optional_string_arg(&arguments, "pane_ref")? {
                    if arguments.get("pane").is_some() {
                        return Err("provide either pane_ref or pane, not both".to_owned());
                    }
                    tool_result(service.read_pane_events_by_ref(
                        token,
                        &pane_ref,
                        Cursor::after(after_seq),
                        limit,
                    ))
                } else {
                    let pane = pane_arg(&arguments)?;
                    tool_result(service.read_pane_events(
                        token,
                        &pane,
                        Cursor::after(after_seq),
                        limit,
                    ))
                }
            }
            "request_watch" => {
                let tab_id = optional_u32_arg(&arguments, "tab_id")?;
                let pane_id = optional_u32_arg(&arguments, "pane_id")?;
                if tab_id.is_some() != pane_id.is_some() {
                    return Err("tab_id and pane_id must be provided together".to_owned());
                }
                let label = arguments
                    .get("label")
                    .and_then(Value::as_str)
                    .unwrap_or("agent requested pane")
                    .to_owned();
                let requester = optional_string_arg(&arguments, "requester")?;
                let request = StoreReader::new(&self.state_dir)
                    .write_watch_request(token, tab_id, pane_id, label, requester)
                    .map_err(|error| error.to_string())?;
                Ok(mcp_tool_output(
                    format!("watch request {} is pending", request.request_id),
                    request,
                ))
            }
            _ => Err(format!("unknown tool: {name}")),
        }
    }
}

fn tool_result<T: serde::Serialize>(
    result: Result<crate::tools::ToolOutput<T>, ToolError>,
) -> Result<Value, String> {
    result
        .map(|output| mcp_tool_output(output.content, output.data))
        .map_err(|error| format!("{error:?}"))
}

fn mcp_tool_output<T: serde::Serialize>(content: String, data: T) -> Value {
    json!({
        "content": [{ "type": "text", "text": content }],
        "structuredContent": data,
        "isError": false,
    })
}

fn mcp_tool_error(error: String) -> Value {
    json!({
        "content": [{ "type": "text", "text": error }],
        "isError": true,
    })
}

fn initialize_result() -> Value {
    json!({
        "protocolVersion": PROTOCOL_VERSION,
        "capabilities": { "tools": {} },
        "serverInfo": {
            "name": "zellij-mcp-sidecar",
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

fn tools_list_result() -> Value {
    json!({ "tools": [
        tool("get_watch_status", "Report whether plugin capture state is fresh", json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false,
        })),
        tool("get_watch_request_status", "Report the latest watch request lifecycle state", json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false,
        })),
        tool("list_watched_panes", "List panes currently approved for reading", json!({
            "type": "object",
            "properties": {},
            "additionalProperties": false,
        })),
        tool("read_pane_snapshot", "Read a bounded latest snapshot for one watched pane", json!({
            "type": "object",
            "properties": {
                "pane_ref": { "type": "string", "description": "Pane reference from list_watched_panes" },
                "pane": { "type": "object" },
                "limit": { "type": "integer", "minimum": 0, "maximum": 200 }
            },
            "oneOf": [
                { "required": ["pane_ref"] },
                { "required": ["pane"] }
            ],
            "additionalProperties": false,
        })),
        tool("read_pane_events", "Read watched pane output after a cursor sequence", json!({
            "type": "object",
            "properties": {
                "pane_ref": { "type": "string", "description": "Pane reference from list_watched_panes" },
                "pane": { "type": "object" },
                "after_seq": { "type": "integer", "minimum": 0 },
                "limit": { "type": "integer", "minimum": 0, "maximum": 200 }
            },
            "oneOf": [
                { "required": ["pane_ref"] },
                { "required": ["pane"] }
            ],
            "additionalProperties": false,
        })),
        tool("request_watch", "Ask Zellij to prompt the user to choose and approve a pane to watch", json!({
            "type": "object",
            "properties": {
                "tab_id": { "type": "integer", "minimum": 0, "description": "Optional target tab; provide with pane_id to request a known pane" },
                "pane_id": { "type": "integer", "minimum": 0, "description": "Optional target pane; provide with tab_id to request a known pane" },
                "requester": { "type": "string", "description": "Optional label for the MCP client or agent asking for access" },
                "label": { "type": "string" }
            },
            "oneOf": [
                { "required": ["tab_id", "pane_id"] },
                { "not": { "anyOf": [
                    { "required": ["tab_id"] },
                    { "required": ["pane_id"] }
                ]}}
            ],
            "additionalProperties": false,
        })),
    ]})
}

fn tool(name: &str, description: &str, input_schema: Value) -> Value {
    json!({
        "name": name,
        "description": description,
        "inputSchema": input_schema,
    })
}

fn ok_response(id: Value, result: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "result": result })
}

fn error_response(id: Value, code: i64, message: &str, data: impl serde::Serialize) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": code,
            "message": message,
            "data": data,
        }
    })
}

fn pane_arg(arguments: &Value) -> Result<PaneIdentity, String> {
    let pane = arguments
        .get("pane")
        .ok_or_else(|| "missing pane".to_owned())?;
    serde_json::from_value(pane.clone()).map_err(|error| format!("invalid pane: {error}"))
}

fn optional_u32_arg(arguments: &Value, key: &str) -> Result<Option<u32>, String> {
    arguments.get(key).map_or(Ok(None), |value| {
        let value = value.as_u64().ok_or_else(|| format!("invalid {key}"))?;
        u32::try_from(value)
            .map(Some)
            .map_err(|_| format!("{key} is too large"))
    })
}

fn optional_u64_arg(arguments: &Value, key: &str, default: u64) -> Result<u64, String> {
    arguments.get(key).map_or(Ok(default), |value| {
        value.as_u64().ok_or_else(|| format!("invalid {key}"))
    })
}

fn optional_string_arg(arguments: &Value, key: &str) -> Result<Option<String>, String> {
    arguments.get(key).map_or(Ok(None), |value| {
        value
            .as_str()
            .map(|value| Some(value.to_owned()))
            .ok_or_else(|| format!("invalid {key}"))
    })
}

fn optional_usize_arg(arguments: &Value, key: &str, default: usize) -> Result<usize, String> {
    let value = optional_u64_arg(arguments, key, default as u64)?;
    usize::try_from(value).map_err(|_| format!("{key} is too large"))
}
