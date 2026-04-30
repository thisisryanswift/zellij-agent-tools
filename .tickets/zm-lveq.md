---
id: zm-lveq
status: closed
deps: []
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 0
assignee: Ryan Swift
parent: zm-17ly
---
# Bound capture store retention and cleanup

captures.jsonl is append-only, so terminal output can persist indefinitely on disk after revocation. The in-memory buffer is bounded but the on-disk state needs explicit retention, compaction, and cleanup semantics.

## Acceptance Criteria

Capture storage enforces a documented max record, byte, or time bound; revocation either purges prior records for that pane or records an explicit non-deletion policy in UI/docs with a cleanup command; sidecar reads continue to fail closed when state is malformed or unsafe; tests cover retention compaction, revoked-pane cleanup behavior, and no leaked content in errors; docs explain what remains on disk and how to clear it.

