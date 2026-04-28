---
id: zm-8xd3
status: closed
deps: [zm-ed4w]
links: []
created: 2026-04-26T16:33:20Z
type: feature
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Expose primitive MCP pane tools

Expose list_watched_panes, read_pane_snapshot, read_pane_events, and get_watch_status with bounded outputs and explicit tool errors.

## Acceptance Criteria

Watched panes can be listed/read; unwatched, revoked, closed, stale, and over-limit reads return clear errors; cursors avoid duplicate output.


## Notes

**2026-04-26T20:19:37Z**

Completed U6 primitive tool layer: added tools.rs with ToolService primitives get_watch_status, list_watched_panes, read_pane_snapshot, and read_pane_events over the authenticated StoreReader. Tools return human-readable content plus structured data and explicit ToolError variants for unauthorized, capture unavailable/stale, pane_not_selected, pane_identity_mismatch, permission_revoked, bounds_exceeded, and invalid store state. Added tool_contract tests for listing watched panes, bounded snapshots, cursor deltas without duplicates, unwatched pane errors, identity mismatch, revoked pane errors, and over-limit reads. Updated docs/mcp-tools.md with concrete tool names, outputs, and error semantics. Verified cargo fmt, cargo test -p zellij-mcp-sidecar, cargo test -p zellij-mcp-shared, cargo test -p zellij-mcp-plugin --lib, and cargo build -p zellij-mcp-plugin --target wasm32-wasip1.
