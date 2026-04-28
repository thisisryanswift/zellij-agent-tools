---
id: zm-ltdm
status: closed
deps: []
links: []
created: 2026-04-27T16:19:02Z
type: task
priority: 2
assignee: Ryan Swift
---
# Fix pipe-based unwatch revocation reliability

During human-assisted `zm-3dpe` verification, `zellij action pipe --name zellij-mcp-unwatch-focused -- ok` did not revoke the focused watched pane even though `zellij action list-panes --json` showed terminal_8 focused and marked `WATCHED | human-lifecycle`. Earlier log entries also showed repeated Zellij `Action CliPipe did not complete within 1s timeout` and `Received unknown message from client` errors around pipe usage. Investigate whether the plugin `pipe` handler is not receiving messages, whether focus state is stale inside plugin `PaneUpdate`, or whether command invocation needs targeting/configuration.

Fixed by making unwatch revoke the focused watched pane when available, or safely fall back to the single watched pane when exactly one pane is watched. Live smoke verified `zellij-mcp-unwatch-focused` removes the `WATCHED |` title marker.
