---
id: zm-4ho8
status: closed
deps: [zm-zwhb, zm-9bxz]
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Capture watched pane output

Capture bounded output for watched panes and publish watch/buffer state through the IPC selected by the feasibility spike.

## Acceptance Criteria

Only watched pane output is published; future-only default is enforced; explicit current/recent inclusion is bounded; revocation stops publishing; high-volume output reports limits.


## Notes

**2026-04-26T19:57:22Z**

Completed U4 capture path: added capture.rs with CaptureEngine, RenderedPane, CaptureRecord, normalization, per-pane bounded OutputBuffer use, watched-only filtering, revocation stop behavior, retention/truncation metadata, and JSONL publication wiring from PaneRenderReport in the Zellij plugin. Updated architecture docs to record file IPC, rendered-viewport capture limitations, freshness/permission responsibilities, and sidecar permission enforcement. Verified cargo test -p zellij-mcp-plugin --lib, cargo build -p zellij-mcp-plugin --target wasm32-wasip1, cargo test -p zellij-mcp-shared, and cargo build -p zellij-mcp-sidecar.
