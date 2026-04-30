---
id: zm-j2vl
status: closed
deps: []
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 0
assignee: Ryan Swift
parent: zm-17ly
---
# Make consent boundary match captured viewport

The docs describe future-oriented capture, but the implementation captures the full current viewport on the next render report after approval. This can expose pre-consent visible output unless the product explicitly chooses current-visible sharing.

## Acceptance Criteria

The product decision is explicit: either future-only capture or current-visible-plus-future capture; implementation matches that decision; if future-only, approval seeds/skips the current viewport and captures only later changes; if current-visible, the Zellij prompt says current visible contents will be shared; tests prove pre-consent viewport lines are or are not exposed according to the chosen decision; README and runbook use the same wording.

