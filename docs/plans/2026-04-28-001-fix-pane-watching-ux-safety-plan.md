---
title: fix: Harden zellij-mcp pane watching UX and safety
type: fix
status: active
date: 2026-04-28
ticket: zm-17ly
---

# fix: Harden zellij-mcp pane watching UX and safety

## Overview

Turn the v1 pane-watching prototype into a reliable agent-facing observation channel. The current architecture is directionally right: Zellij owns consent, the sidecar exposes read-only MCP primitives, and no pane is watched by default. The review follow-up is about making that model work in real MCP clients while tightening consent, retention, revocation, pane identity, and cursor semantics.

---

## Problem Frame

The intended workflow is simple: a user running commands in Zellij can let an agent follow a chosen pane instead of manually copying build output and logs. Dogfooding showed the current MCP surface can strand the agent after consent: the client may see that one pane is watched but cannot obtain or pass the pane identity needed to read it.

The safety review also found mismatches between documented consent and actual capture behavior. Captures are bounded in memory but append indefinitely on disk, the current viewport can include pre-consent output, and revoke/reapprove can expose old records unless reads are tied to a consent epoch.

---

## Requirements Trace

- R1. Agents can list and read watched panes through OpenCode/ToolHive without copying raw `PaneIdentity` JSON.
- R2. Captured output is bounded at rest and has explicit cleanup or retention behavior.
- R3. Consent copy accurately states whether current visible contents, future output, disk retention, no-redaction limits, and downstream client retention apply.
- R4. Revocation and reapproval cannot expose output from an earlier consent lifecycle.
- R5. Pane identity remains stable for normal live-pane title changes while still preventing consent from following pane ID reuse.
- R6. Viewport, delta, and cursor-loss semantics are explicit and tested; agents do not silently miss retained output or mistake duplicate viewport lines for new terminal events.
- R7. Agent-requested watches do not require agents to know raw tab and pane IDs; the trusted Zellij UI owns pane selection and approval.
- R8. Status tools distinguish sidecar setup, plugin readiness, permission state, no active request, pending request, stale plugin state, and watched pane count.
- R9. User-initiated focused-pane sharing is a one-action flow; explicit user invocation is approval and should not require an additional modal confirmation.

---

## Scope Boundaries

- Keep v1 read-only. Do not add `send_keys`, `run_command`, `write_to_pane`, or watch-all behavior.
- Keep Zellij as the user-visible consent authority.
- Do not treat this as a hard sandbox against same-UID local processes.
- Do not promise automatic secret redaction in this phase.
- Do not add semantic debugging tools such as `debug_build_failure`; agents should compose primitive reads.

---

## Context & Research

### Relevant Code and Patterns

- `crates/mcp-server/src/mcp.rs` defines the MCP transport schemas and currently uses an untyped nested `pane` object for reads.
- `crates/mcp-server/src/tools.rs` contains the shared tool service and terse text fallback for `list_watched_panes`.
- `crates/zellij-plugin/src/main.rs` owns plugin request polling, approval handling, pane identity generation, title marking, and capture publication.
- `crates/zellij-plugin/src/capture.rs` converts render reports into captured records and currently appends the full viewport when it changes.
- `crates/shared/src/buffer.rs` already models bounded in-memory cursor reads and stale cursor metadata.
- `docs/mcp-tools.md`, `docs/architecture/pane-watching.md`, and `docs/v1-runbook.md` document the intended v1 safety boundary.

### Institutional Learnings

- Keep tools primitive and composable; do not encode debugging workflows into MCP tools.
- User and agent should share the same source of truth for watched panes.
- Test outcome and lifecycle invariants rather than exact agent tool-call sequences.

### External References

- Existing plan: `docs/plans/2026-04-26-001-feat-zellij-pane-watching-mcp-plan.md`.
- Follow-up epic: `zm-17ly`.

---

## Key Technical Decisions

- Preserve explicit approval. The pane picker recommendation changes who selects the pane target, not whether the user approves sharing.
- Treat user-initiated share actions as approval. If the user explicitly invokes a Zellij watch-focused action, requiring a second `y/n` prompt adds friction without adding meaningful safety.
- Prefer simple pane references for MCP clients. `pane_ref` should be copyable in text and accepted by read tools; full `PaneIdentity` can remain internal or advanced.
- Decide capture boundary before polishing copy. Future-only capture and current-visible-plus-future capture are both viable, but code, prompt, tests, and docs must agree.
- Add consent epochs or equivalent lifecycle boundaries. Watch state alone is not enough to prevent old records from becoming readable after reapproval.
- Treat render reports as viewport observations unless true delta semantics are implemented. Tool names and output metadata should not imply a lossless append-only terminal log unless the code provides one.

---

## Open Questions

### Resolved During Planning

- Should the agent-requested picker replace approval? No. It should replace agent-side raw pane targeting for the common flow while preserving Zellij-side user choice and approval.
- Should user-initiated focused-pane sharing still show the approval prompt? No. The user action itself is approval; the UI should show visible watched state and make revocation easy.
- Should terminal-control tools be introduced as part of this work? No. They need a separate approval and security model.

### Deferred to Implementation

- Exact `pane_ref` format: choose during implementation, but it should be stable enough for one session and opaque enough to avoid agents reconstructing unsafe identities.
- Capture store representation: append-and-compact, per-pane files, or rewritten bounded state are all acceptable if retention and atomicity are tested.
- Viewport strategy: implement true deltas only if the render report data supports a trustworthy diff; otherwise rename/reframe the tools around viewport frames.

---

## Implementation Units

- U1. **MCP pane references and text fallback**

**Ticket:** `zm-pqdl`

**Goal:** Make watched panes readable from OpenCode/ToolHive without raw JSON hand-copying.

**Requirements:** R1

**Dependencies:** None

**Files:**
- Modify: `crates/mcp-server/src/mcp.rs`
- Modify: `crates/mcp-server/src/tools.rs`
- Test: `crates/mcp-server/tests/mcp_transport.rs`
- Test: `crates/mcp-server/tests/tool_contract.rs`
- Modify: `docs/mcp-tools.md`
- Modify: `docs/v1-runbook.md`

**Approach:**
- Add a text-visible `pane_ref` to `list_watched_panes` output.
- Accept `pane_ref` in `read_pane_snapshot` and `read_pane_events`.
- Keep strict validation so a pane ref only resolves to a currently watched, fresh, identity-matching pane.
- Keep structured output, but do not rely on clients exposing `structuredContent` to the model.

**Test scenarios:**
- Happy path: a watched pane list includes `pane_ref`, tab, pane ID, state, and stats in text content.
- Happy path: `read_pane_snapshot` with `pane_ref` returns the same output as the full identity path.
- Error path: an unknown, stale, revoked, or mismatched `pane_ref` fails without captured content in the error.
- Integration: MCP `tools/list` exposes a schema OpenCode can render with usable arguments.

**Verification:**
- From an MCP client, an agent can call list, copy/use the returned ref, and read a watched pane without manual raw JSON.

---

- U2. **Bounded capture storage and cleanup**

**Ticket:** `zm-lveq`

**Goal:** Make captured output bounded at rest and explicit about cleanup after revocation.

**Requirements:** R2, R3

**Dependencies:** None

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/mcp-server/src/store.rs`
- Modify: `crates/mcp-server/src/doctor.rs`
- Test: `crates/mcp-server/tests/consent_lifecycle.rs`
- Test: `crates/mcp-server/tests/doctor.rs`
- Modify: `docs/architecture/pane-watching.md`
- Modify: `docs/v1-runbook.md`

**Approach:**
- Enforce a maximum retained on-disk capture window by bytes, records, time, or a combination.
- Decide whether revocation purges records for the pane or keeps a bounded audit window with explicit UI/docs copy.
- Avoid raw captured output in diagnostics, cleanup logs, and error messages.
- Keep state files private and fail closed when compaction or validation sees malformed state.

**Test scenarios:**
- Happy path: fresh bounded records remain readable for watched panes.
- Edge case: output beyond the retention limit is compacted or dropped with metadata.
- Error path: malformed state during or after compaction fails closed.
- Security: revoked pane content is purged or clearly unavailable according to the selected policy.

**Verification:**
- The on-disk state cannot grow indefinitely and docs accurately describe cleanup behavior.

---

- U3. **Consent boundary for current viewport capture**

**Ticket:** `zm-j2vl`

**Goal:** Align implementation, prompt copy, and docs on whether approval shares current visible contents or only future output.

**Requirements:** R3

**Dependencies:** None

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/capture.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Test: `crates/zellij-plugin/src/capture.rs`
- Test: `crates/zellij-plugin/src/state.rs`
- Modify: `README.md`
- Modify: `docs/architecture/pane-watching.md`

**Approach:**
- If choosing future-only capture, seed or skip the current viewport at approval so the first returned content is post-approval change.
- If choosing current-visible-plus-future, make the consent prompt explicit and update the docs that currently imply future-oriented capture.
- Keep existing scrollback out of scope unless separately approved.

**Test scenarios:**
- Happy path: approved pane returns content that matches the chosen capture boundary.
- Edge case: pre-consent visible lines are either skipped or included according to the chosen policy.
- Error path: denied permission or canceled approval captures nothing.

**Verification:**
- A reviewer can read the prompt, docs, and tests and see the same consent boundary.

---

- U4. **Consent epochs for revoke and reapprove**

**Ticket:** `zm-xegg`

**Goal:** Prevent old output from becoming readable again after revocation and later reapproval.

**Requirements:** R4

**Dependencies:** U2

**Files:**
- Modify: `crates/shared/src/protocol.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/zellij-plugin/src/capture.rs`
- Modify: `crates/mcp-server/src/tools.rs`
- Test: `crates/zellij-plugin/src/state.rs`
- Test: `crates/zellij-plugin/src/capture.rs`
- Test: `crates/mcp-server/tests/tool_contract.rs`

**Approach:**
- Introduce an approval epoch, consent generation, or equivalent lifecycle marker.
- Ensure capture records and reads are scoped to the currently approved epoch.
- Clear in-memory buffers or make previous-epoch records unreadable on revoke.

**Test scenarios:**
- Happy path: watched output is readable during the active epoch.
- Error path: after revoke, old identity reads return `PermissionRevoked` or equivalent.
- Edge case: watched output, revoke, reapprove, snapshot before new output returns no old lines.
- Integration: latest-output fallback never crosses consent epoch boundaries.

**Verification:**
- Revocation is a real data boundary, not just a UI state transition.

---

- U5. **Stable pane identity for live panes**

**Ticket:** `zm-nqgw`

**Goal:** Avoid staling consent when a live terminal pane changes title while preserving protection against pane ID reuse.

**Requirements:** R5

**Dependencies:** None

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/shared/src/pane_identity.rs`
- Test: `crates/zellij-plugin/src/state.rs`
- Test: `crates/shared/src/pane_identity.rs`

**Approach:**
- Stop using mutable title/command changes as pane replacement signals while the raw pane remains present.
- Keep title and command as display metadata outside the core identity.
- Increment generation only on disappearance/reappearance or another stable lifecycle signal.

**Test scenarios:**
- Happy path: watched pane remains watched after normal title changes.
- Edge case: watched title prefix does not change identity.
- Error path: raw pane ID reused after disappearance does not inherit consent.
- Integration: pane metadata updates still show current display labels in the UI and MCP summaries.

**Verification:**
- Normal terminal title churn does not break an approved watch.

---

- U6. **Viewport and cursor-loss semantics**

**Ticket:** `zm-3lmn`

**Goal:** Make read events honest and loss-aware.

**Requirements:** R6

**Dependencies:** U2

**Files:**
- Modify: `crates/zellij-plugin/src/capture.rs`
- Modify: `crates/mcp-server/src/tools.rs`
- Modify: `crates/shared/src/protocol.rs`
- Test: `crates/zellij-plugin/src/capture.rs`
- Test: `crates/mcp-server/tests/tool_contract.rs`
- Modify: `docs/mcp-tools.md`
- Modify: `docs/architecture/pane-watching.md`

**Approach:**
- Decide whether `read_pane_events` should become true deltas or be renamed/reframed around viewport frames.
- If keeping events, avoid emitting unchanged overlapping viewport lines as new terminal output.
- Detect stale cursors and store-window loss using oldest/newest sequence metadata.
- Return recovery metadata instead of silently skipping unknown output.

**Test scenarios:**
- Happy path: cursor reads return new content according to the selected semantics.
- Edge case: viewport transitions with overlapping lines do not misrepresent unchanged lines as new output unless explicitly marked.
- Error path: cursor older than retained output returns a stale/lost cursor error.
- Error path: records dropped by store retention are reported as lost rather than silently omitted.

**Verification:**
- Agents can reason about whether they are seeing a complete recent delta, a viewport frame, or a lossy recovery point.

---

- U10. **Instant focused-pane sharing**

**Ticket:** `zm-e4dt`

**Goal:** Make explicit user-initiated sharing a one-action flow.

**Requirements:** R9

**Dependencies:** None

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Test: `crates/zellij-plugin/src/state.rs`
- Modify: `README.md`
- Modify: `docs/v1-runbook.md`

**Approach:**
- Change the focused-pane watch pipe/keybind path so explicit user invocation immediately watches the focused terminal pane.
- Preserve visible watched markers and quick unwatch behavior.
- Keep agent-initiated requests on the separate picker/approval path so agents cannot bypass consent.
- Handle already-watched, no-focused-pane, stale-pane, and plugin-pane cases without exposing output.

**Test scenarios:**
- Happy path: user invokes watch-focused on a focused terminal pane and it becomes watched without a prompt.
- Edge case: invoking watch-focused on an already watched pane leaves one watched record and refreshes visible state safely.
- Error path: no focused terminal pane produces a notice and does not create a watch.
- Error path: focused plugin/non-terminal panes cannot be watched.
- Integration: unwatch-focused revokes the instant share and future reads fail with revoked/not-selected behavior.

**Verification:**
- A user can share the current pane with one intentional Zellij action and revoke it just as quickly.

---

- U7. **Agent-requested Zellij pane picker**

**Ticket:** `zm-akqk`

**Goal:** Let agents ask the user to share a pane without knowing raw tab/pane IDs.

**Requirements:** R7

**Dependencies:** U1, U10

**Files:**
- Modify: `crates/mcp-server/src/mcp.rs`
- Modify: `crates/mcp-server/src/store.rs`
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Test: `crates/zellij-plugin/src/state.rs`
- Test: `crates/mcp-server/tests/mcp_transport.rs`
- Modify: `docs/mcp-tools.md`

**Approach:**
- Add a request mode where the agent supplies intent or label, not a target pane ID.
- The plugin shows a trusted Zellij pane picker with current pane metadata.
- The user chooses a pane and approves or cancels in Zellij.
- Direct targeted requests remain possible when the target is already known, but they are not the primary UX.

**Test scenarios:**
- Happy path: generic watch request opens a picker and approving one pane grants only that pane.
- Edge case: user cancels or no panes are available, and no watch is created.
- Error path: pane disappears between picker display and approval, resulting in stale/no watch.
- Integration: read tools can consume the watched pane ref after picker approval.

**Verification:**
- The agent can say "please share the build pane" and the user can complete selection without copying IDs.

---

- U8. **Request ownership and consent copy hardening**

**Ticket:** `zm-r67f`

**Goal:** Bind approval to an immutable request and make consent copy honest about sharing and retention.

**Requirements:** R3, R7

**Dependencies:** U3, U7

**Files:**
- Modify: `crates/mcp-server/src/store.rs`
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Test: `crates/mcp-server/tests/consent_lifecycle.rs`
- Test: `crates/zellij-plugin/src/state.rs`
- Modify: `README.md`
- Modify: `docs/v1-runbook.md`

**Approach:**
- Reject or queue new requests while one is pending.
- Clear only the active request ID that the plugin processed.
- Display agent labels as untrusted notes, not trusted pane metadata.
- Expand prompt copy to cover current/future sharing policy, no redaction, disk retention, and downstream MCP client retention.

**Test scenarios:**
- Happy path: approving a request updates the status for the same immutable request ID.
- Error path: a second request while pending is rejected or queued predictably.
- Error path: stale request clearing does not remove a newer queued request.
- Security: malicious labels cannot spoof prompt structure or trusted pane metadata.

**Verification:**
- The user approves exactly the request and pane shown in the UI.

---

- U9. **Readiness, no-request status, and notification preparation**

**Tickets:** `zm-5aa4`, `zm-uze7`

**Goal:** Make status legible before adding notification polish.

**Requirements:** R8

**Dependencies:** None for `zm-5aa4`; `zm-uze7` depends on `zm-5aa4`.

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Modify: `crates/mcp-server/src/store.rs`
- Modify: `crates/mcp-server/src/tools.rs`
- Modify: `crates/mcp-server/src/mcp.rs`
- Test: `crates/mcp-server/tests/tool_contract.rs`
- Test: `crates/mcp-server/tests/mcp_transport.rs`
- Modify: `docs/mcp-tools.md`
- Modify: `docs/v1-runbook.md`

**Approach:**
- Publish plugin readiness independent of capture records.
- Return an explicit no-request state when no watch request has been made.
- Show accurate plugin/sidecar/readiness state in the UI or remove unwired status labels.
- After status states are clean, emit MCP notifications for request decisions so agents can stop polling.

**Test scenarios:**
- Happy path: plugin alive with zero watched panes reports ready and zero watched.
- Happy path: no request returns an explicit no-request response.
- Error path: stale plugin, denied permissions, and missing status are distinguishable.
- Integration: notification payloads map to the same request lifecycle states as polling.

**Verification:**
- Agents and users can tell whether the system is ready, waiting, denied, stale, or idle.

---

## System-Wide Impact

- **Interaction graph:** Zellij plugin, file-backed state, sidecar tool service, MCP schemas, and docs all need to agree on pane references, consent epochs, and request lifecycle.
- **Error propagation:** Errors should remain explicit tool-level errors with no captured output in failure messages.
- **State lifecycle risks:** Request replacement, compaction, revoke/reapprove, plugin restart, sidecar restart, and pane ID reuse are the main lifecycle seams.
- **API surface parity:** CLI and MCP should share semantics, but MCP may need more ergonomic schemas than the raw CLI JSON path.
- **Integration coverage:** Unit tests should cover reducers and buffers; transport tests should cover actual MCP response shapes and text fallback.
- **Unchanged invariants:** No write-to-pane tools, no watch-all mode, no silent pane output at startup, and no hidden agent-only watch state.

---

## Risks & Dependencies

| Risk | Mitigation |
|------|------------|
| Pane refs make access too easy to guess | Treat refs as resolvers into current watched state only, not authorization tokens. Continue requiring token, freshness, identity, state, and epoch checks. |
| Store compaction races with plugin writes | Use atomic rewrite/rename or a simpler per-pane bounded file strategy with tests for malformed partial writes. |
| Future-only capture loses useful context | Make current-visible sharing an explicit opt-in or a clearly stated default rather than silently capturing it. |
| Viewport diffing creates false confidence | If true deltas are not reliable, rename/reframe tools around viewport frames instead of pretending they are terminal events. |
| Consent copy becomes too verbose for Zellij UI | Use concise default copy with a visible state dir/client label and move longer details to docs/runbook. |

---

## Documentation / Operational Notes

- Update `README.md` and `docs/v1-runbook.md` with the tested OpenCode/ToolHive happy path after U1.
- Keep docs explicit that same-UID local processes remain outside the hard security boundary.
- Keep examples focused on build/test/log output, not secrets.
- Add a cleanup/recovery section once capture retention behavior is implemented.

---

## Ticket Map

| Ticket | Title | Priority | Plan Unit |
|--------|-------|----------|-----------|
| `zm-17ly` | Harden zellij-mcp pane watching UX and safety | P0 | Epic |
| `zm-pqdl` | Fix MCP pane references for client compatibility | P0 | U1 |
| `zm-lveq` | Bound capture store retention and cleanup | P0 | U2 |
| `zm-j2vl` | Make consent boundary match captured viewport | P0 | U3 |
| `zm-xegg` | Prevent stale output after revoke and reapprove | P0 | U4 |
| `zm-nqgw` | Stabilize pane identity across title changes | P1 | U5 |
| `zm-3lmn` | Define viewport delta and cursor loss semantics | P1 | U6 |
| `zm-e4dt` | Make focused-pane sharing an instant user action | P1 | U10 |
| `zm-akqk` | Add Zellij pane picker for agent watch requests | P1 | U7 |
| `zm-r67f` | Harden watch request ownership and consent copy | P1 | U8 |
| `zm-5aa4` | Publish plugin readiness and no-request status | P2 | U9 |
| `zm-uze7` | Emit MCP notifications for watch request decisions | P2 | U9 |

---

## Sources & References

- Related plan: `docs/plans/2026-04-26-001-feat-zellij-pane-watching-mcp-plan.md`
- MCP contract docs: `docs/mcp-tools.md`
- Architecture docs: `docs/architecture/pane-watching.md`
- Runbook: `docs/v1-runbook.md`
