---
id: zm-r67f
status: closed
deps: [zm-j2vl, zm-akqk]
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Harden watch request ownership and consent copy

The prompt currently displays a partly agent-controlled label and single-file request IPC can replace a pending request. The user should approve an immutable request with clear copy about the requester, target, sharing, retention, and untrusted label.

## Acceptance Criteria

Pending requests cannot be overwritten silently; new requests are rejected or queued while one is pending; approval/denial is bound to the immutable request_id and target shown in the prompt; agent-supplied labels are marked as untrusted notes; prompt copy names the local MCP client/session when available, target pane, current/future sharing policy, no-redaction caveat, disk retention behavior, and downstream client retention; tests cover request replacement, stale request clearing, denied request, and prompt label sanitization.

