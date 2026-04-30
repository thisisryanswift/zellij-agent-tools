---
id: zm-e4dt
status: closed
deps: []
links: []
created: 2026-04-28T17:15:16Z
type: feature
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Make focused-pane sharing an instant user action

User-initiated sharing should not require a second y/n prompt. When the user explicitly invokes the watch-focused action from Zellij, that action itself is approval: mark the focused pane watched, show visible watched state, and keep revocation equally quick.

## Acceptance Criteria

Invoking the focused-pane watch action immediately watches the focused terminal pane without opening the approval prompt; the watched pane marker/title updates visibly; invoking the unwatch action revokes access quickly; no agent-initiated request can use this bypass; no pane output is shared before the user action; tests cover focused pane success, no focused pane, non-terminal/plugin pane, already-watched pane, and unwatch behavior; docs distinguish user-initiated instant share from agent-initiated approval.

