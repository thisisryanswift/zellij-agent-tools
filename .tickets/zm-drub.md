---
id: zm-drub
status: closed
deps: [zm-8xd3]
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Harden lifecycle privacy and docs

Finalize lifecycle semantics, privacy copy, no-content logging behavior, documentation, and end-to-end demo acceptance.

## Acceptance Criteria

Startup exposes zero panes; pane A selection doesn't expose pane B; revocation fails future reads; pane id reuse doesn't inherit consent; docs cover consent, bounds, client retention, and no-write-v1.


## Notes

**2026-04-26T20:25:50Z**

Completed U7 hardening: added lifecycle/privacy tests for startup exposing no content, pane A not exposing pane B, revocation errors, pane id reuse identity mismatch, sidecar restart/stale fail-closed, user-only state/token file permissions, unsafe permissions rejected, and tool errors not including captured output. Updated README, architecture, and MCP tool docs with manual demo path, consent/bounds/no-watch-default/no-write-v1 behavior, client retention warning, no automatic secret redaction claim, pane lifecycle semantics, and no-content-in-errors guidance. Verified cargo fmt, cargo test -p zellij-mcp-sidecar, cargo test -p zellij-mcp-shared, cargo test -p zellij-mcp-plugin --lib, and cargo build -p zellij-mcp-plugin --target wasm32-wasip1.
