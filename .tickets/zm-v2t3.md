---
id: zm-v2t3
status: closed
deps: []
links: []
created: 2026-04-28T14:40:43Z
type: task
priority: 2
assignee: Ryan Swift
---
# Validate MCP client configuration end to end

## 2026-04-28 progress

- ToolHive/OpenCode request path reached the plugin once the plugin was launched with `state_dir=/host/target/zellij-mcp-toolhive-20260428114647`.
- User approved the y/n prompt and the plugin wrote fresh watched-pane records into the ToolHive state directory.
- Sidecar CLI verified `list-watched` and `read-snapshot` can read pane 24 output, including `opencode toolhive validation passed 1777394125`.
- Fixed plugin config handling for `PluginConfigurationChanged`, added a visible `state dir:` diagnostic line, fixed MCP `list_watched_panes` structured output to return an object, and documented the `/host/target/...` path mapping.
- ToolHive workload was restarted after rebuilding `zellij-mcp-sidecar:local`; this invalidated the current OpenCode MCP HTTP session with `Session not found`. Final OpenCode-tool verification needs an OpenCode reconnect/restart.
