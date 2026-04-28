---
id: zm-zwhb
status: closed
deps: [zm-51hq]
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Build Zellij consent UI state

Implement Zellij plugin pane discovery, explicit watch/unwatch consent flow, watched state visibility, and UI states for permission/stale/disconnected conditions.

## Acceptance Criteria

Plugin starts with zero watched panes; selecting pane A watches only A; cancellation leaves state unchanged; stale pane and restart behavior are tested.


## Notes

**2026-04-26T19:44:47Z**

Completed U3 consent UI state: added testable ConsentState reducer with pane rows, pending confirmation, watch/revoke/stale states, permission/sidecar UI states, and restart-ephemeral behavior. Added minimal Zellij UI rendering and key wiring: j/k move, w request watch, Enter confirm, Esc cancel, u revoke. Replaced spike auto-capture main with no-watch-default consent UI. Verified cargo test -p zellij-mcp-plugin --lib, cargo build -p zellij-mcp-plugin --target wasm32-wasip1, cargo test -p zellij-mcp-shared, and cargo build -p zellij-mcp-sidecar.
