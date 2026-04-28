---
id: zm-6xe6
status: closed
deps: []
links: []
created: 2026-04-27T15:09:03Z
type: task
priority: 2
assignee: Ryan Swift
---
# Separate watch freshness from capture freshness

Sidecar currently reports CaptureStale when a watch is approved but no fresh capture record has arrived. Split consent/watch freshness from pane output freshness so approved panes remain visible and readable as no-output-yet instead of stale.

