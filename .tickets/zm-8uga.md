---
id: zm-8uga
status: closed
deps: [zm-9bxz]
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Scaffold Rust workspace and architecture docs

Create the Rust workspace, README, architecture docs, MCP tool docs, and initial shared/plugin/server crates described by U1.

## Acceptance Criteria

Workspace structure exists; docs state hybrid architecture, safety model, scope boundaries, and no-watch-default behavior.


## Notes

**2026-04-26T19:10:56Z**

Completed U1 scaffold: added README, pane-watching architecture doc, MCP tool boundary doc, shared crate scaffold, and workspace membership. Renamed spike crates to final scaffold names zellij-mcp-sidecar and zellij-mcp-plugin. Verified with cargo fmt, cargo build -p zellij-mcp-sidecar, and cargo build -p zellij-mcp-plugin --target wasm32-wasip1.
