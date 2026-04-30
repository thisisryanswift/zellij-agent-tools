---
title: feat: Add Agent Companion Consent UI
type: feat
status: active
date: 2026-04-29
---

# feat: Add Agent Companion Consent UI

## Overview

Make the Zellij MCP consent UI feel like an agent companion instead of a persistent wall of text. The plugin should appear when the user or agent needs it, identify who is asking, get out of the way after decisions, and preserve the current session-scoped consent boundary. Cross-session pane access remains out of scope for v1.

---

## Problem Frame

The current architecture is safe and increasingly usable, but the interaction model still feels too manual: the plugin stays visible even when it is not needed, agent requests do not carry a first-class requester identity, and the user has to infer why the consent pane appeared. A v1 release should make the plugin feel summoned by agent activity while keeping Zellij as the trusted consent surface.

---

## Requirements Trace

- R1. The plugin auto-shows when a pending watch request requires user action.
- R2. The plugin can auto-hide after approve/deny/cancel/manual watch actions without hiding while the user is actively deciding.
- R3. Agent-requested prompts display a requester label distinct from the untrusted agent note.
- R4. Request identity remains immutable and single-flight; requester metadata must not reintroduce overwrite/race risk.
- R5. Plugin UI clearly states it is showing panes from the current Zellij session only.
- R6. Multi-agent support is explicit enough for v1: requests can identify a requester, but pending requests remain single-flight.
- R7. Agent companion placement is investigated, but layout control remains plugin-owned and conservative for v1.

---

## Scope Boundaries

- Do not let agents directly rearrange Zellij panes or send terminal input.
- Do not watch panes from other Zellij sessions in v1.
- Do not implement a multi-request queue in v1; keep one pending request at a time.
- Do not require requester identity for backward compatibility with existing MCP clients; default to a local MCP client label.

### Deferred to Follow-Up Work

- True cross-session consent and reading: requires a separate session-scoped consent model.
- Multi-agent request queue: useful after single-request requester identity is proven.
- Adjacent/stacked placement near the requester pane: depends on reliably mapping MCP clients to Zellij panes.

---

## Context & Research

### Relevant Code and Patterns

- `crates/zellij-plugin/src/main.rs` already calls `show_self(false)` when a watch request is accepted by the plugin.
- `crates/zellij-plugin/src/main.rs` already supports `zellij-mcp-show-status` and `zellij-mcp-hide-status` pipes.
- `crates/zellij-plugin/src/state.rs` stores immutable prompt metadata: `request_id`, `requested_at_ms`, target label, and untrusted note.
- `crates/shared/src/protocol.rs` owns `WatchRequest` and `WatchRequestStatus`, the right place for requester metadata.
- `crates/mcp-server/src/mcp.rs` owns the `request_watch` MCP schema and argument parsing.
- `crates/mcp-server/src/store.rs` already rejects replacing pending requests.

### Institutional Learnings

- Recent dogfooding showed that persistent plugin visibility adds visual noise; the UI should appear when needed and otherwise be manually summonable.
- Recent dogfooding also showed that session boundaries are easy to confuse with OS windows; the UI should name the current Zellij session/scope.

### External References

- Zellij plugin API supports `show_self`/`hide_self`, key events, and session/application state events through the plugin lifecycle and command API.

---

## Key Technical Decisions

- Auto-show/hide is plugin-owned, not agent-owned: this preserves the consent boundary and avoids giving agents layout control.
- Requester label is structured metadata, not part of the agent note: this lets the UI trust the field as MCP/client context while still marking freeform labels as untrusted.
- Single-flight pending request remains the v1 multi-agent behavior: a second agent sees `RequestPending` rather than silently replacing the active request.
- Companion placement is staged behind instrumentation/research: do not implement adjacency until the stack can map MCP requesters to Zellij panes reliably.

---

## Open Questions

### Resolved During Planning

- Should the agent directly stack/unstack the plugin pane? No. The plugin may manage its own visibility, but agents should not control Zellij layout in v1.
- Should requester identity be required? No. It should be optional, with a safe default.
- Should cross-session panes be watchable in v1? No. Current session only.

### Deferred to Implementation

- Exact auto-hide delay after approval/denial: choose during dogfooding, likely 1-2 seconds or immediate after non-request manual actions.
- Whether `hide_self` after request decision causes surprising focus behavior in Zellij: verify live.
- Whether MCP client metadata can reliably distinguish OpenCode instances behind ToolHive: start with user-provided `requester`/`client_label` argument.

---

## High-Level Technical Design

> *This illustrates the intended approach and is directional guidance for review, not implementation specification. The implementing agent should treat it as context, not code to reproduce.*

```mermaid
sequenceDiagram
    participant Agent as MCP client / agent
    participant Sidecar as zellij-mcp sidecar
    participant Plugin as Zellij plugin
    participant User as User in Zellij

    Agent->>Sidecar: request_watch(label, requester?)
    Sidecar->>Sidecar: reject if request pending
    Sidecar->>Plugin: watch-request.json
    Plugin->>Plugin: show_self(false)
    Plugin->>User: Request panel with requester + target + note
    User->>Plugin: approve / deny
    Plugin->>Sidecar: status + watch records
    Plugin->>Plugin: hide_self after decision
    Agent->>Sidecar: read watched pane via pane_ref
```

---

## Implementation Units

- U1. **Auto-show and auto-hide consent plugin**

**Goal:** Make the plugin appear for pending requests and disappear after completed decisions or manual actions when appropriate.

**Requirements:** R1, R2

**Dependencies:** None

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Test: `crates/zellij-plugin/src/state.rs`

**Approach:**
- Keep existing `show_self(false)` when an agent request becomes active.
- Add a small plugin-owned visibility policy for post-decision hiding.
- Hide after approve, deny, expired, stale, and cancel paths only after status has been written.
- Consider hiding after manual `w`/`u` actions, but keep manual show/hide pipes as override.
- Do not hide while a pending prompt remains active.

**Patterns to follow:**
- Existing request lifecycle in `crates/zellij-plugin/src/main.rs`.
- Existing `zellij-mcp-show-status` / `zellij-mcp-hide-status` pipes.

**Test scenarios:**
- Happy path: agent request is accepted by plugin -> plugin show path is invoked and prompt remains visible.
- Happy path: user approves request -> status is written, watch records publish, hide is scheduled/invoked.
- Error path: request expires before approval -> expired status is written and plugin hides/clears request.
- Edge case: user cancels pending prompt -> denied status is written and plugin hides/clears request.
- Edge case: no active prompt -> timer heartbeat does not repeatedly hide a manually opened dashboard.

**Verification:**
- Agent request summons the plugin without manual `show-status`.
- Decision completes and plugin gets out of the way without dropping status/capture records.

---

- U2. **Add requester metadata to watch requests**

**Goal:** Make the prompt say who is asking without treating the freeform agent note as trusted identity.

**Requirements:** R3, R4, R6

**Dependencies:** None

**Files:**
- Modify: `crates/shared/src/protocol.rs`
- Modify: `crates/mcp-server/src/store.rs`
- Modify: `crates/mcp-server/src/mcp.rs`
- Modify: `crates/mcp-server/src/main.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Test: `crates/mcp-server/tests/mcp_transport.rs`
- Test: `crates/mcp-server/tests/consent_lifecycle.rs`
- Test: `crates/zellij-plugin/src/state.rs`

**Approach:**
- Add optional `requester` or `client_label` to `WatchRequest` and `WatchRequestStatus`.
- MCP `request_watch` accepts this field but defaults to `local MCP client` when absent.
- CLI targeted request can accept an optional requester only if doing so does not complicate positional parsing; otherwise defaults are fine.
- Plugin prompt renders `Requester: <value>` separately from `Agent note (untrusted)`.
- Preserve single-flight pending request protection.

**Patterns to follow:**
- Optional `tab_id` / `pane_id` handling in `crates/mcp-server/src/mcp.rs`.
- Existing label sanitization in `crates/zellij-plugin/src/state.rs`.

**Test scenarios:**
- Happy path: MCP request with requester `OpenCode` -> pending status and plugin prompt carry requester.
- Happy path: MCP request without requester -> status and prompt use default local client label.
- Error path: malicious requester string with newline/control chars -> prompt/status sanitize it.
- Error path: second request with different requester while first pending -> rejected and first requester remains in status.

**Verification:**
- Prompt distinguishes requester identity from untrusted note.
- Existing clients still work without passing requester.

---

- U3. **Clarify current-session scope in the UI**

**Goal:** Reduce confusion when users have multiple Zellij windows/sessions by stating that the plugin only lists panes from the current session.

**Requirements:** R5

**Dependencies:** None

**Files:**
- Modify: `crates/zellij-plugin/src/main.rs`
- Modify: `crates/zellij-plugin/src/ui.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Test: `crates/zellij-plugin/src/state.rs`

**Approach:**
- Surface the configured/current session ID in the plugin header.
- Add concise copy near `PANES`: `Current session only`.
- Optionally subscribe to `SessionUpdate` later only to show other sessions as a hint, not to watch them.

**Patterns to follow:**
- Existing `session_id` configuration in `crates/zellij-plugin/src/main.rs`.
- Current compact dashboard rendering in `crates/zellij-plugin/src/ui.rs`.

**Test scenarios:**
- Happy path: state/session label appears in render data/path and pane list scope copy is stable.
- Edge case: no panes reported -> empty state still says current session only.

**Verification:**
- User can tell why panes from other Zellij sessions are absent.

---

- U4. **Investigate companion placement feasibility**

**Goal:** Determine whether v1 can place/show the plugin near the requesting agent pane without granting agents layout control.

**Requirements:** R7

**Dependencies:** U2

**Files:**
- Modify: `docs/plans/2026-04-29-001-feat-agent-companion-consent-ui-plan.md`
- Create or modify: `docs/architecture/pane-watching.md`

**Approach:**
- Research Zellij APIs/actions available to plugins for moving/floating/stacking their own pane.
- Determine whether MCP requesters can be mapped to a Zellij terminal pane from existing process metadata, pane command, or explicit requester args.
- Record whether companion placement is feasible for v1, and if so create a follow-up implementation ticket.

**Patterns to follow:**
- Existing architecture docs that separate plugin consent authority from sidecar/MCP access.

**Test scenarios:**
- Test expectation: none -- this is an investigation/documentation unit.

**Verification:**
- A documented decision exists: defer, implement minimal self-placement, or require explicit user configuration.

---

- U5. **Document v1 companion workflow**

**Goal:** Make the launch, request, approval, auto-hide, and requester-label behavior clear for end users.

**Requirements:** R1-R7

**Dependencies:** U1, U2, U3

**Files:**
- Modify: `README.md`
- Modify: `docs/v1-runbook.md`
- Modify: `docs/mcp-tools.md`

**Approach:**
- Document the intended normal workflow: plugin starts with session/layout, auto-shows for requests, auto-hides after decisions, can be manually shown for controller/status.
- Document requester label semantics and that agent notes are untrusted.
- Document current-session-only scope.

**Patterns to follow:**
- Existing v1 setup and ToolHive sections.

**Test scenarios:**
- Test expectation: none -- documentation-only unit.

**Verification:**
- A new user can understand when the plugin should appear and why it cannot see panes from other sessions.

---

## System-Wide Impact

- **Interaction graph:** MCP request args, sidecar request files, plugin prompt state, plugin visibility commands, and UI rendering all participate in the request flow.
- **Error propagation:** `RequestPending` remains the safe multi-agent behavior until queues exist.
- **State lifecycle risks:** Auto-hide must not run before request status/watch records are published.
- **API surface parity:** MCP schema and CLI/store request structs must stay aligned when requester metadata is added.
- **Integration coverage:** Raw MCP transport tests should prove requester/default behavior because OpenCode wrappers may lag schema changes.
- **Unchanged invariants:** Agents still cannot control terminals, send keys, watch all panes, or directly manipulate Zellij layout.

---

## Risks & Dependencies

| Risk | Mitigation |
|------|------------|
| Auto-hide hides important status too quickly | Keep manual show pipe and tune hide behavior through dogfooding. |
| Requester label is mistaken for strong authentication | Label it as client-provided context unless/ until ToolHive/OpenCode can provide authenticated identity. |
| Multiple agents compete for one prompt | Preserve single-flight pending request and return `RequestPending`. |
| Companion placement requires unsafe layout control | Defer until feasibility is proven and keep control plugin-owned. |

---

## Documentation / Operational Notes

- Update setup docs to recommend launching the plugin from layout/config for normal use.
- Keep development docs using `launch-plugin --skip-plugin-cache` for WASM dogfooding.
- Add a v1 note that panes are current Zellij session only.

---

## Sources & References

- Related code: `crates/zellij-plugin/src/main.rs`
- Related code: `crates/zellij-plugin/src/state.rs`
- Related code: `crates/zellij-plugin/src/ui.rs`
- Related code: `crates/shared/src/protocol.rs`
- Related code: `crates/mcp-server/src/mcp.rs`
- Related code: `crates/mcp-server/src/store.rs`
- Related docs: `docs/architecture/pane-watching.md`
