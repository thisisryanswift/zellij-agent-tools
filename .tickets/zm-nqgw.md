---
id: zm-nqgw
status: closed
deps: []
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Stabilize pane identity across title changes

Pane identity generation currently incorporates mutable title/command fingerprint changes. Normal terminal title changes can stale an otherwise valid watch even though the same pane is still alive.

## Acceptance Criteria

Normal title changes, watched title prefixes, and command display changes do not revoke or stale consent for the same live pane; pane ID reuse after disappearance still does not inherit consent; title and command remain available as display metadata; tests cover watched pane title changes, pane disappearance/reappearance, and reused raw pane IDs.

