---
id: zm-3lmn
status: closed
deps: [zm-lveq]
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 1
assignee: Ryan Swift
parent: zm-17ly
---
# Define viewport delta and cursor loss semantics

read_pane_events sounds like append-only terminal events, but viewport capture appends every visible line whenever the viewport changes. Cursor reads can also silently skip data when retention or STORE_READ_LIMIT drops records.

## Acceptance Criteria

Tool names/docs accurately describe viewport frame semantics or implementation emits true deltas; duplicate unchanged visible lines are avoided or explicitly marked as repeated viewport content; stale/lost cursors return a clear tool error with recovery metadata instead of silently skipping; tests cover viewport growth, partial viewport overlap, stale cursor, and store-window loss.

