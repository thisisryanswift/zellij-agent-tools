---
id: zm-lecj
status: closed
deps: []
links: []
created: 2026-04-26T16:33:20Z
type: epic
priority: 1
assignee: Ryan Swift
---
# Build user-directed Zellij pane watching for coding agents

Implement the plan in docs/plans/2026-04-26-001-feat-zellij-pane-watching-mcp-plan.md: a hybrid Zellij plugin plus MCP sidecar where users explicitly select panes and agents can read bounded watched output.

## Acceptance Criteria

Plan implementation units U0-U7 are completed; no panes are observable by default; watched pane reads are bounded and revocable.


## Notes

**2026-04-26T20:26:05Z**

All child implementation units U0-U7 are closed. Final verification passed: cargo fmt, cargo test -p zellij-mcp-sidecar, cargo test -p zellij-mcp-shared, cargo test -p zellij-mcp-plugin --lib, and cargo build -p zellij-mcp-plugin --target wasm32-wasip1. V1 invariants covered by tests/docs: no panes observable by default, explicit watched-pane reads only, bounded output/cursors/truncation metadata, revocation fails future reads, pane id reuse fails identity checks, token/freshness/private-file gates fail closed, no write-to-pane tools.
