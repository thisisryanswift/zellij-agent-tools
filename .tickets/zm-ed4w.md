---
id: zm-ed4w
status: closed
deps: [zm-4ho8]
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-lecj
---
# Implement MCP sidecar auth and store reader

Implement stdio MCP sidecar foundation, store reader, per-session capability validation, freshness checks, and fail-closed behavior.

## Acceptance Criteria

Sidecar serves no content before valid plugin sync; unauthorized/missing token is rejected; desynchronized or stale state fails closed.


## Notes

**2026-04-26T20:08:56Z**

Completed U5 sidecar foundation: added auth.rs with private per-session capability token generation/validation, store.rs with private state/capture file initialization, JSONL CaptureRecord parsing, freshness/future-skew checks, and fail-closed errors for missing plugin sync, unauthorized token, malformed/desynchronized state, stale state, and unsafe permissions. Updated CLI init/read to require token for reads and documented MCP trust/capability boundary. Added consent_lifecycle tests for authenticated reads, no plugin sync, missing/invalid token, stale after restart, malformed state, and future timestamp. Verified cargo fmt, cargo test -p zellij-mcp-sidecar, cargo test -p zellij-mcp-shared, cargo test -p zellij-mcp-plugin --lib, and cargo build -p zellij-mcp-plugin --target wasm32-wasip1.
