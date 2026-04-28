---
id: zm-e79y
status: closed
deps: []
links: []
created: 2026-04-27T16:10:50Z
type: task
priority: 2
assignee: Ryan Swift
---
# Make Zellij plugin permission approval testable

Live request lifecycle verification needs a deterministic way to launch the plugin with permissions granted or to approve the Zellij permission prompt. During `zm-3dpe` live testing, `zellij action send-keys y` against the plugin pane did not grant permissions and produced Zellij "Received unknown message from client" / "Client sent over 1000 consecutive unknown messages" errors. Without permission approval, the plugin does not poll `watch-request.json` or publish heartbeat records.

Closed as non-blocking for v1: human approval is acceptable for live verification, and permission automation is a test harness concern rather than product behavior. Reopen if we add automated end-to-end Zellij tests.
