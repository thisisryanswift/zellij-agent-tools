---
id: zm-51hq
status: closed
deps: [zm-8uga]
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Define shared protocol and buffer model

Define shared protocol types for pane identity, watch state, captured output, cursors, truncation, bounds, and errors.

## Acceptance Criteria

Tests cover cursor reads, empty buffers, retention truncation, long lines, stale cursors, and pane identity mismatch.


## Notes

**2026-04-26T19:13:55Z**

Completed U2 shared contract scaffold: added protocol.rs, pane_identity.rs, and buffer.rs with serde-ready shared types for cursors, watch states, watched panes, capture events, read errors, compound pane identity, buffer bounds, truncation metadata, and bounded output reads. Tests cover cursor deltas, empty buffers, retention truncation, UTF-8-safe long-line truncation, stale cursor recovery metadata, and reused pane-id identity mismatch. Verified cargo test -p zellij-mcp-shared, cargo build -p zellij-mcp-sidecar, and cargo build -p zellij-mcp-plugin --target wasm32-wasip1.
