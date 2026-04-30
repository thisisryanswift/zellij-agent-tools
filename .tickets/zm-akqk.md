---
id: zm-akqk
status: closed
deps: [zm-pqdl, zm-e4dt]
links: []
created: 2026-04-28T17:08:50Z
type: feature
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Add Zellij pane picker for agent watch requests

Agent-requested watch flow should not require the agent to know raw tab_id and pane_id. Preserve explicit user approval, but let the trusted Zellij plugin own pane selection when an agent asks to share a pane.

## Acceptance Criteria

A new or revised request_watch flow can ask the plugin to prompt the user to choose a pane from the current Zellij pane list; the user sees pane metadata and approves/denies inside Zellij; direct request by pane_ref or tab/pane remains available only when already known and safe; no unwatched pane output is exposed during selection; tests cover picker request, approve, deny, stale pane, and no-selection/cancel behavior.


## Notes

**2026-04-28T17:15:24Z**

Clarified UX direction: this ticket covers agent-initiated sharing, not user-initiated focused-pane sharing. Agent calls request_watch with a reason/label, then the trusted Zellij plugin shows a pane picker where the user chooses the target pane and approves or denies. Keep this separate from zm-e4dt, where the user action itself is approval.
