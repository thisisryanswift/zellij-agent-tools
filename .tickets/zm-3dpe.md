---
id: zm-3dpe
status: closed
deps: []
links: []
created: 2026-04-27T15:09:03Z
type: task
priority: 2
assignee: Ryan Swift
---
# Add request lifecycle for agent-requested pane watches

Track pending, approved, denied, expired, and revoked watch requests so MCP clients can distinguish waiting-for-user from denied or stale plugin state.

Implemented core lifecycle plumbing:

- sidecar writes `watch-request-status.json` as `Pending` with private permissions
- sidecar exposes `request-status` / `get_watch_request_status`
- plugin publishes `Approved`, `Denied`, `Stale`, and `Revoked` when it processes an agent request
- tests cover pending status through store/tool layers and agent request targeting/missing-pane behavior in plugin state

Live verification with human approval confirmed:

- `Pending` after `request-watch`
- `Approved` after pressing `y` in the plugin prompt
- watched pane title marker changed to `WATCHED | human-lifecycle`
- approved pane appears in `list-watched`
- `Stale` when requesting a missing pane
- `Denied` after pressing `n` in the plugin prompt

Revoked status remains blocked by unreliable pipe-based unwatch handling; tracked separately in `zm-ltdm`.
