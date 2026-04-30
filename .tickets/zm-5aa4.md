---
id: zm-5aa4
status: closed
deps: []
links: []
created: 2026-04-28T17:08:50Z
type: feature
priority: 2
assignee: Ryan Swift
parent: zm-17ly
---
# Publish plugin readiness and no-request status

get_watch_status depends on capture records and get_watch_request_status lacks a clean no-request state. Agents and users need to distinguish sidecar initialized, plugin connected, permissions granted, zero watched panes, no active request, stale plugin, and capture unavailable.

## Acceptance Criteria

Plugin publishes a heartbeat/readiness status independent of watched pane output; get_watch_status reports plugin freshness, permission state, watched count, and setup guidance without requiring a watched pane; get_watch_request_status returns an explicit no-request response when no request exists; plugin UI sidecar/status copy is either accurate or removed; tests cover zero watched panes with plugin alive, no request, stale plugin, denied permissions, and current request states.

