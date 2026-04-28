---
id: zm-0veh
status: closed
deps: []
links: []
created: 2026-04-27T15:56:54Z
type: task
priority: 2
assignee: Ryan Swift
---
# Stabilize pane identity across resize

Live verification created two watched identities for the same terminal pane after the plugin split changed `pane_content_columns` from 108 to 53. Remove viewport size from the pane fingerprint or otherwise keep identity stable across layout/resize changes without allowing raw pane ID reuse to inherit consent.
