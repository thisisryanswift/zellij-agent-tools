---
id: zm-17ly
status: closed
deps: []
links: [zm-uze7]
created: 2026-04-28T17:08:21Z
type: epic
priority: 0
assignee: Ryan Swift
---
# Harden zellij-mcp pane watching UX and safety

Review follow-up epic for making zellij-mcp actually pleasant and safe to use with agents. The v1 architecture is sound, but dogfooding and review found MCP client compatibility gaps, retention/consent risks, and lifecycle correctness issues that should be addressed before broader use.

## Acceptance Criteria

OpenCode can discover and read watched panes without raw JSON hand-copying; consent copy accurately describes what is shared and retained; captured output is bounded at rest; revocation and reapproval cannot expose stale output; pane identity remains stable for normal title changes; viewport/cursor semantics are explicit and tested.

