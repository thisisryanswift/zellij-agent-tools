---
id: zm-uze7
status: open
deps: [zm-5aa4]
links: [zm-17ly]
created: 2026-04-28T14:37:38Z
type: task
priority: 2
assignee: Ryan Swift
---
# Emit MCP notifications for watch request decisions

Deferred from v1 after end-to-end ToolHive/OpenCode validation passed. Keep as v2 polish so agents can avoid polling request status.

## Notes

**2026-04-29T15:44:01Z**

Investigated during v1 companion work. MCP has logging/tool-list notifications, but no standard request-decision/tool-result-changed notification. ToolHive/OpenCode cannot be assumed to wake agents from logging notifications, and the stdio sidecar would need an async watcher path plus client support. Documented polling get_watch_request_status as the v1 contract; keep this ticket open as v2 polish.
