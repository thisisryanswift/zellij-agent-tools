---
id: zm-csmp
status: closed
deps: []
links: []
created: 2026-04-29T15:26:49Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Auto-show and auto-hide Zellij consent plugin

## Acceptance Criteria

The plugin auto-shows when an agent watch request becomes active; after approve, deny, cancel, expiry, or stale-target handling, status/watch records are published before the plugin hides; manual show/hide pipes still work; the plugin does not hide while a prompt is still active; tests cover request decision paths and no-prompt heartbeat behavior.

## Plan

See `docs/plans/2026-04-29-001-feat-agent-companion-consent-ui-plan.md` U1.
