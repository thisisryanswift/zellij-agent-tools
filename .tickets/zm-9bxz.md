---
id: zm-9bxz
status: closed
deps: []
links: []
created: 2026-04-26T16:33:20Z
type: task
priority: 0
assignee: Ryan Swift
parent: zm-lecj
---
# Spike IPC and capture feasibility

Prove one plugin-to-sidecar communication path end-to-end before full implementation. Record the selected IPC, freshness, cleanup, permissions, and rejected alternatives in spikes/ipc-capture-feasibility.md.

## Acceptance Criteria

A selected pane's bounded output reaches the sidecar; revocation/plugin stop prevents new reads; stale state is rejected; captured output is not world-readable if files are used.


## Notes

**2026-04-26T17:11:18Z**

Partial spike implemented. Added draft Zellij plugin capture code, a temporary Rust sidecar reader, and spikes/ipc-capture-feasibility.md. Verified sidecar compile, happy-path JSONL read, private-file rejection, and stale-state rejection. Remaining blocker: run plugin inside real Zellij; repo lacks plugin build scaffold and wasm32-wasip1 target is not installed, so the ticket stays in_progress rather than closed.

**2026-04-26T17:16:51Z**

Review follow-up: tightened spike code after security review. Plugin no longer creates the capture directory/file and now requires state_dir config; it appends only to a sidecar-initialized file. Plugin now watches focused terminal pane instead of first terminal pane. Sidecar freshness now validates plugin-authored captured_at records instead of file mtime, reads tail without loading whole file, and rejects non-regular/symlinked state paths. Sidecar verification still passes. Remaining blocker unchanged: real Zellij/WASM plugin run is not proven yet.

**2026-04-26T17:19:36Z**

Second review follow-up: fixed future captured_at handling so records more than 2s ahead of local time are rejected instead of staying fresh indefinitely. Verified with rustc-built sidecar and a future timestamp record.

**2026-04-26T17:27:45Z**

Continued spike: added Cargo workspace/manifests and installed wasm32-wasip1. Sidecar builds with cargo. Plugin does not compile against zellij-tile 0.43.1 because ReadPaneContents and PaneRenderReport are absent; it compiles against zellij-tile 0.44.1. Launching from the current Zellij 0.43.1 session produced no capture records, so the plugin capture path remains unproven until running in Zellij 0.44.x+. Also confirmed local 0.43.1 can dump the focused pane via zellij action dump-screen, which may be useful as a CLI fallback but is not the planned plugin consent model.

**2026-04-26T18:49:32Z**

Spike succeeded on Zellij 0.44.1: plugin requested ReadApplicationState/ReadPaneContents, captured terminal_0 viewport records into sidecar-initialized target/zellij-mcp-spike-live/captures.jsonl, and sidecar read fresh JSONL records. After stopping plugin, sidecar rejected stale state after freshness window. Key implementation notes: launch hyphenated Cargo artifact target/wasm32-wasip1/debug/zellij-mcp-spike-plugin.wasm, use /host/... path from plugin, and keep .cargo/config.toml exporting _start for wasm32-wasip1.
