---
id: zm-xegg
status: closed
deps: [zm-lveq]
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 0
assignee: Ryan Swift
parent: zm-17ly
---
# Prevent stale output after revoke and reapprove

Revocation changes watch state but does not create a new capture epoch or clear pane buffers. Reapproving the same PaneIdentity can make pre-revocation output readable again before new output arrives.

## Acceptance Criteria

Each approval has an authorization epoch or equivalent lifecycle boundary; reads only return records from the current approved epoch; revocation clears relevant in-memory buffers or makes old records unreadable; watched output -> revoke -> reapprove -> snapshot before new output returns no old lines; tests cover revoke, reapprove, stale records, and latest_output_record behavior.

