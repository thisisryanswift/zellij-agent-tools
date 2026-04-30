---
id: zm-sk3t
status: closed
deps: []
links: []
created: 2026-04-29T15:26:49Z
type: task
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Add requester metadata to watch requests

## Acceptance Criteria

MCP `request_watch` accepts optional requester/client label metadata; missing metadata defaults to a local MCP client label; request status and plugin prompt carry sanitized requester separately from the untrusted agent note; pending request overwrite protection remains intact; tests cover explicit requester, default requester, sanitized malicious requester, and replacement rejection.

## Plan

See `docs/plans/2026-04-29-001-feat-agent-companion-consent-ui-plan.md` U2.
