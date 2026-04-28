---
title: feat: Build user-directed Zellij pane watching for coding agents
type: feat
status: active
date: 2026-04-26
---

# feat: Build user-directed Zellij pane watching for coding agents

## Overview

Build a hybrid Zellij plugin plus MCP sidecar that lets a user explicitly select terminal panes for a coding agent to inspect. Zellij owns user-visible consent, pane discovery, and capture; the MCP sidecar exposes bounded primitive tools so agents can inspect watched build/log output without copy/paste.

The v1 product rule is: no pane is observable by default. The user must opt in per pane, watched state must be visible, and revocation must immediately stop future snapshot and delta reads.

---

## Problem Frame

The user runs commands such as builds, tests, logs, or dev servers in separate Zellij panes while a coding agent works elsewhere. Today, relevant errors and logs have to be copied and pasted into the agent conversation manually. The desired outcome is user-directed terminal awareness: the user can tell the agent to watch specific panes, and the agent can inspect those panes as issues arise.

MCP is a good agent-facing interface, but it should not be the capture authority. Zellij is the right place to make pane selection visible and consentful; the sidecar MCP server is the right place to provide stable tool schemas, bounded reads, cursor-based deltas, and client compatibility.

---

## Requirements Trace

- R1. Users can explicitly select one or more Zellij panes to make observable to coding agents.
- R2. No panes are watched or readable by default at startup, reconnect, or sidecar restart.
- R3. Watched pane state is visible to the user and can be revoked by the user.
- R4. Agents can list watched panes and read bounded snapshots/deltas from watched panes through MCP tools.
- R5. MCP tools refuse unwatched, stale, closed, or identity-mismatched panes with clear errors.
- R6. Captured output is bounded by retention, response size, cursor, and truncation metadata.
- R7. Plugin/sidecar state fails closed when disconnected, desynchronized, unauthorized, or missing consent.
- R8. V1 avoids agent-driven writes to terminal panes.

---

## Scope Boundaries

- V1 will not watch all panes automatically.
- V1 will not let agents send text, keystrokes, or commands into panes.
- V1 will not expose environment variables, full terminal history, or all session data by default.
- V1 will not attempt semantic failure diagnosis beyond exposing bounded terminal context.
- V1 will not rely on hidden agent-only watch state; the Zellij plugin remains the consent source of truth.
- V1 will not require network exposure; local stdio MCP plus local IPC/state is the default.

### Deferred to Follow-Up Work

- Problem classification and alerts: future iteration after capture and read tools are reliable.
- Event streaming/subscriptions: future iteration after polling/delta semantics are proven.
- Write-to-pane tools: future iteration requiring explicit approval gates and a separate security review.
- Persisted watch consent across sessions: future iteration; v1 consent is session-local and ephemeral.

---

## Context & Research

### Relevant Code and Patterns

- `opencode.json` is currently the only root project file; implementation scaffolding does not exist yet.
- `.opencode/skills/ce-agent-native-architecture/references/mcp-tool-design.md` recommends primitive MCP tools instead of workflow-shaped tools.
- `.opencode/skills/ce-agent-native-architecture/references/shared-workspace-architecture.md` recommends shared observable state between user and agent surfaces.
- `.opencode/skills/ce-agent-native-architecture/references/dynamic-context-injection.md` supports exposing current runtime context such as pane, command, cwd, and recent output.

### Institutional Learnings

- Start with primitives such as list, read, watch, unwatch, and status; do not encode agent judgment into tools like `debug_build_failure`.
- The user and agent should observe the same source of truth rather than separate state models.
- Test outcomes and state transitions, not exact agent tool-call sequences.

### External References

- Zellij plugins are WASM/WASI plugins with Rust as the supported plugin language: <https://zellij.dev/documentation/plugins>
- Zellij plugin API exposes lifecycle, commands, events, permissions, pipes, and workers: <https://zellij.dev/documentation/plugin-api>
- Zellij permissions relevant to v1 include `ReadApplicationState` and `ReadPaneContents`: <https://zellij.dev/documentation/plugin-api-permissions.html>
- Zellij pane content APIs include `get_pane_scrollback` and `PaneRenderReport`: <https://zellij.dev/documentation/plugin-api-commands.html> and <https://zellij.dev/documentation/plugin-api-events.html>
- MCP tools should expose clear schemas/results and use user-visible controls for sensitive operations: <https://modelcontextprotocol.io/specification/2025-11-25/server/tools.md>
- MCP stdio transport is suitable for local client-launched sidecars: <https://modelcontextprotocol.io/specification/2025-11-25/basic/transports.md>
- Rust MCP SDK `rmcp` is an official SDK option: <https://github.com/modelcontextprotocol/rust-sdk>

---

## Key Technical Decisions

- Use a hybrid architecture from v1: Zellij plugin for user-visible selection/capture, sidecar MCP server for agent-facing tools and buffering.
- Use a Rust workspace initially: Zellij plugin requires Rust/WASM, and a Rust MCP sidecar allows shared protocol/state types across crates.
- Use stdio MCP transport for v1: it is the most compatible local agent integration and avoids exposing a listening network server.
- Keep plugin as consent source of truth: the sidecar must fail closed when plugin state is unavailable, stale, or contradictory.
- Default to future-only capture on watch selection, with a separate explicit confirmation option for including the current visible screen or last N lines. Existing scrollback may contain content the user did not intend to expose, so pre-consent output is never included silently.
- Bind consent to compound pane identity: session, tab, pane id, observed generation/fingerprint, and command/cwd metadata where available.
- Store bounded local state only: retain recent output in per-pane ring buffers with sequence numbers, cursors, truncation, and dropped-event metadata.
- Normalize text by default: strip or tame ANSI/control sequences for agent consumption; raw/ANSI output is optional and bounded later.
- Treat command/cwd metadata as sensitive: default MCP output should use command basename and `$HOME`-collapsed cwd unless the user opts into richer metadata.
- Add a mandatory feasibility spike before full implementation: prove one plugin-to-sidecar communication path end-to-end before locking the IPC design.

---

## Open Questions

### Resolved During Planning

- Should v1 be plugin-only, sidecar-only, or hybrid? Resolved as hybrid from start.
- Should agents observe panes by default? Resolved as no; only user-selected panes are observable.
- Should MCP expose high-level debugging workflows? Resolved as no; expose primitives and let agents reason.
- Should v1 include write-to-pane tools? Resolved as no; writing is deferred.

### Deferred to Implementation

- Exact Zellij pane identity fields: verify which stable identifiers and timestamps are available in current `zellij-tile` APIs.
- Exact IPC mechanism between plugin and sidecar: resolved by the mandatory feasibility spike before feature implementation proceeds.
- Exact default buffer sizes: start with conservative constants, then tune from real build/log usage.
- Exact MCP SDK ergonomics: confirm current `rmcp` APIs during scaffold implementation.

---

## Output Structure

    Cargo.toml
    README.md
    docs/
      architecture/pane-watching.md
      mcp-tools.md
      plans/2026-04-26-001-feat-zellij-pane-watching-mcp-plan.md
    crates/
      shared/
        Cargo.toml
        src/lib.rs
        src/protocol.rs
        src/buffer.rs
        src/pane_identity.rs
      zellij-plugin/
        Cargo.toml
        src/lib.rs
        src/state.rs
        src/capture.rs
        src/ui.rs
      mcp-server/
        Cargo.toml
        src/main.rs
        src/tools.rs
        src/store.rs
        src/auth.rs
        tests/tool_contract.rs
        tests/consent_lifecycle.rs
    spikes/
      ipc-capture-feasibility.md

---

## High-Level Technical Design

> *This illustrates the intended approach and is directional guidance for review, not implementation specification. The implementing agent should treat it as context, not code to reproduce.*

```mermaid
flowchart LR
  User[User in Zellij] --> Plugin[Zellij plugin]
  Plugin --> Consent[Watch registry]
  Plugin --> Capture[Bounded pane capture]
  Consent --> Store[Local state / IPC]
  Capture --> Store
  Agent[Coding agent] --> MCP[MCP sidecar]
  MCP --> Store
  MCP --> Agent
```

```mermaid
stateDiagram-v2
  [*] --> Unwatched
  Unwatched --> Watched: user selects pane
  Watched --> Revoked: user deselects pane
  Watched --> Stale: pane closes or identity mismatch
  Watched --> Suspended: plugin/sidecar disconnected
  Suspended --> Watched: plugin resyncs valid consent
  Suspended --> Unwatched: consent unavailable
  Revoked --> Unwatched
  Stale --> [*]
```

---

## Implementation Units

- U0. **IPC and capture feasibility spike**

**Goal:** Prove the load-bearing hybrid boundary before building the full protocol and UI.

**Requirements:** R1, R2, R4, R7

**Dependencies:** None

**Files:**
- Create: `spikes/ipc-capture-feasibility.md`
- Create: `crates/zellij-plugin/src/lib.rs`
- Create: `crates/mcp-server/src/main.rs`

**Approach:**
- Build the smallest throwaway vertical slice: plugin observes one user-selected/current pane, captures bounded visible output, publishes it through one candidate IPC path, and the sidecar reads and displays it through a temporary command or MCP tool.
- Evaluate local state files, Zellij pipes, and sidecar helper invocation against Zellij WASI permissions, freshness, cleanup, and user-only access.
- Decide the v1 IPC path before U4/U5 begin. Record path ownership, serialization format, heartbeat/freshness semantics, cleanup behavior, and failure-closed behavior.
- Treat this as planning validation, not production architecture; production code should reuse only pieces that survive review.

**Patterns to follow:**
- Zellij plugin pipes and permissions documentation.
- MCP stdio transport documentation.

**Test scenarios:**
- Happy path: selected pane output reaches the sidecar through the candidate IPC path.
- Error path: revocation or plugin stop makes the sidecar unable to read new output.
- Error path: stale IPC state is detected and rejected.
- Security: captured output is not world-readable on disk if the chosen path uses files.

**Verification:**
- `spikes/ipc-capture-feasibility.md` records the chosen IPC mechanism and why rejected alternatives were not selected.

- U1. **Project scaffold and architecture docs**

**Goal:** Establish the Rust workspace, documented product boundary, and initial development structure.

**Requirements:** R1, R2, R8

**Dependencies:** U0

**Files:**
- Create: `Cargo.toml`
- Create: `README.md`
- Create: `docs/architecture/pane-watching.md`
- Create: `docs/mcp-tools.md`
- Create: `crates/shared/Cargo.toml`
- Create: `crates/shared/src/lib.rs`
- Create: `crates/zellij-plugin/Cargo.toml`
- Create: `crates/zellij-plugin/src/lib.rs`
- Create: `crates/mcp-server/Cargo.toml`
- Create: `crates/mcp-server/src/main.rs`

**Approach:**
- Document v1 as a user-visible observation router: Zellij owns consent and capture; MCP exposes bounded primitive reads.
- Choose Rust workspace to share protocol types between plugin and sidecar.
- Keep setup minimal enough that implementation can validate Zellij and MCP SDK constraints early.

**Patterns to follow:**
- `.opencode/skills/ce-agent-native-architecture/references/mcp-tool-design.md`
- `.opencode/skills/ce-agent-native-architecture/references/shared-workspace-architecture.md`

**Test scenarios:**
- Test expectation: none -- this unit establishes scaffolding and documentation only.

**Verification:**
- Workspace structure exists and docs state the v1 boundaries, non-goals, and hybrid architecture.

- U2. **Shared protocol, pane identity, and bounded buffer model**

**Goal:** Define shared data structures for panes, watches, consent state, captured output events, cursors, truncation, and errors.

**Requirements:** R2, R4, R5, R6, R7

**Dependencies:** U1

**Files:**
- Create: `crates/shared/src/protocol.rs`
- Create: `crates/shared/src/buffer.rs`
- Create: `crates/shared/src/pane_identity.rs`
- Modify: `crates/shared/src/lib.rs`
- Test: `crates/shared/src/buffer.rs`
- Test: `crates/shared/src/pane_identity.rs`

**Approach:**
- Model watch states as `unwatched`, `watched`, `revoked`, `stale`, and `suspended`.
- Use compound pane identity rather than raw pane id alone.
- Use opaque cursors and monotonically increasing sequence numbers for deltas.
- Ensure every buffer response can report oldest/newest sequence, truncation, dropped count, byte count, and line count.

**Execution note:** Implement the buffer and identity behavior test-first because these invariants protect privacy and correctness.

**Patterns to follow:**
- Agent-native shared workspace and dynamic context guidance under `.opencode/skills/ce-agent-native-architecture/references/`.

**Test scenarios:**
- Happy path: appending output events returns a cursor that can later read only newer events.
- Edge case: reading from an empty buffer returns an empty result with valid cursor metadata.
- Edge case: output beyond retention drops oldest events and reports `truncated` plus dropped counts.
- Edge case: very long lines are truncated or chunked predictably according to configured bounds.
- Error path: stale cursor returns a clear error with latest available recovery metadata.
- Error path: pane identity mismatch invalidates prior consent instead of matching a reused pane id.

**Verification:**
- Shared crate defines the stable contract used by both plugin and sidecar, and tests prove retention/cursor/identity invariants.

- U3. **Zellij plugin pane discovery and consent UI**

**Goal:** Build the Zellij plugin surface that lists panes, lets the user mark panes watched/unwatched, and shows visible watched state.

**Requirements:** R1, R2, R3, R5, R7

**Dependencies:** U1, U2

**Files:**
- Create: `crates/zellij-plugin/src/state.rs`
- Create: `crates/zellij-plugin/src/ui.rs`
- Modify: `crates/zellij-plugin/src/lib.rs`
- Test: `crates/zellij-plugin/src/state.rs`

**Approach:**
- Request `ReadApplicationState` and `ReadPaneContents` at plugin load if Zellij requires load-time permission requests. Enforce no-observation-by-default in application state rather than relying on delayed permission prompts.
- Display enough pane context to avoid accidental selection: session/tab, pane id, title, command basename, `$HOME`-collapsed cwd when available, focused state, and watched status.
- Keep consent session-local and ephemeral in v1.
- Ensure cancellation leaves state unchanged.
- Define the concrete consent flow: user opens pane list, focuses a pane, presses the watch action, sees confirmation copy naming the pane and warning that selected output will be readable by the configured local MCP client, then confirms or cancels.
- Define revocation flow: user focuses a watched row, presses the unwatch action, receives immediate confirmation, and future MCP reads fail with `permission_revoked`.
- Include UI states for loading, no panes, permission denied, permission pending, watched with no output yet, capturing, stale pane, sidecar disconnected, and revoked success.

**Patterns to follow:**
- Zellij plugin lifecycle and permission docs.

**Test scenarios:**
- Happy path: plugin starts with zero watched panes even when panes are present.
- Happy path: selecting pane A marks only pane A as watched.
- Edge case: cancelling selection leaves all watch state unchanged.
- Edge case: tab rename or pane movement preserves consent only when compound identity remains valid.
- Error path: pane closes during selection and becomes stale rather than watched.
- Error path: plugin restart resets ephemeral consent unless implementation explicitly restores a valid session-local registry.

**Verification:**
- Plugin state reducer enforces no-watch-default, user-only selection, visible watch state, and stale pane handling.

- U4. **Zellij pane capture and local state publication**

**Goal:** Capture bounded output for watched panes and publish pane/watch/buffer state to the sidecar through the chosen local channel.

**Requirements:** R3, R4, R5, R6, R7

**Dependencies:** U2, U3

**Files:**
- Create: `crates/zellij-plugin/src/capture.rs`
- Modify: `crates/zellij-plugin/src/state.rs`
- Modify: `crates/zellij-plugin/src/lib.rs`
- Modify: `docs/architecture/pane-watching.md`
- Test: `crates/zellij-plugin/src/capture.rs`

**Approach:**
- Default to future-only capture from the moment a pane becomes watched. If the user explicitly chooses “include current screen” or “include last N lines,” record that consent choice and bound the amount included.
- Treat `PaneRenderReport` as rendered-state capture, not guaranteed lossless append-only log capture. If Zellij cannot provide loss-aware deltas, document v1 as recent rendered viewport watching rather than reliable complete log capture.
- Do not use `get_pane_scrollback` for pre-consent data unless the user explicitly approved current/recent historical inclusion for that pane.
- Publish only watched pane content.
- Make plugin state the source of truth; sidecar should fail closed when plugin state is unavailable or stale.
- Use the IPC path selected by U0 and record freshness, cleanup, and permission behavior in architecture docs.
- If files are used for IPC/state, require user-only permissions, per-session paths, TTL cleanup, deletion on revoke/session end where feasible, and no captured-output content in debug logs.

**Patterns to follow:**
- Zellij `ReadPaneContents`, `PaneRenderReport`, `get_pane_scrollback`, and plugin pipes documentation.

**Test scenarios:**
- Happy path: watched pane output is appended to a bounded buffer with increasing sequence numbers.
- Happy path: unwatched pane output is ignored even when render reports include it.
- Edge case: high-volume output drops oldest retained content and reports truncation metadata.
- Edge case: output that scrolls faster than rendered-state capture can observe is documented as potentially missed unless the spike proves loss-aware capture.
- Edge case: ANSI/progress output is normalized by default into readable text.
- Error path: `ReadPaneContents` denied leaves pane unobservable and reports capture unavailable.
- Error path: user revokes a pane during capture and no further output is published.
- Integration: plugin state publication includes watch registry and buffer metadata the sidecar can consume without broadening access.

**Verification:**
- Captured state contains only selected panes, is bounded, and has explicit truncation/cursor metadata.

- U5. **MCP sidecar transport, auth, and store reader**

**Goal:** Implement the local MCP sidecar foundation that reads plugin-published state, authenticates local access, and fails closed when state is missing or unauthorized.

**Requirements:** R4, R5, R6, R7, R8

**Dependencies:** U2, U4

**Files:**
- Create: `crates/mcp-server/src/store.rs`
- Create: `crates/mcp-server/src/auth.rs`
- Modify: `crates/mcp-server/src/main.rs`
- Test: `crates/mcp-server/tests/consent_lifecycle.rs`

**Approach:**
- Use stdio MCP for v1 agent integration.
- Use a concrete per-session capability boundary selected during U0. At minimum, the sidecar must validate an unguessable session token or equivalent capability, state freshness, and plugin/session identity before serving content.
- Treat plugin state as authoritative; if the sidecar cannot validate current plugin consent, reads fail.
- Avoid any network listener in v1 unless explicitly configured later.
- Define the MCP client trust boundary in docs: watched output is shared with the configured MCP client/agent and may be retained by that client outside this tool's control.

**Patterns to follow:**
- MCP stdio transport docs and local security guidance.

**Test scenarios:**
- Happy path: authenticated sidecar reads current watch registry from plugin-published state.
- Error path: sidecar starts before plugin sync and returns setup/consent unavailable rather than exposing panes.
- Error path: unauthorized local client or missing token is rejected.
- Error path: desynchronized state fails closed.
- Edge case: sidecar restart does not regain access without valid plugin state.

**Verification:**
- Sidecar exposes no terminal content unless current plugin consent state is present and valid.

- U6. **Primitive MCP tools and resources**

**Goal:** Expose bounded agent-facing primitives for listing and reading watched panes.

**Requirements:** R4, R5, R6, R7, R8

**Dependencies:** U5

**Files:**
- Create: `crates/mcp-server/src/tools.rs`
- Modify: `crates/mcp-server/src/main.rs`
- Modify: `docs/mcp-tools.md`
- Test: `crates/mcp-server/tests/tool_contract.rs`
- Test: `crates/mcp-server/tests/consent_lifecycle.rs`

**Approach:**
- Implement primitive tools first: `list_watched_panes`, `read_pane_snapshot`, `read_pane_events`, `get_watch_status`.
- Do not expose `list_watchable_panes` in v1. Pane discovery and selection happen inside the Zellij plugin UI so the agent cannot enumerate unwatched pane metadata.
- Refuse reads for unwatched panes, closed panes, stale identities, revoked consent, or exceeded bounds.
- Return both human-readable `content` and machine-readable structured data when supported.
- Include metadata in every read: pane identity, redacted command/cwd when available, cursor, captured timestamp, line/byte counts, truncation, dropped count, and watch status.

**Technical design:**

Tool result shape should be compatible with MCP clients that only display text while still preserving structured content for clients that support it. Use explicit tool-level errors for user-correctable conditions such as `pane_not_selected`, `pane_identity_mismatch`, `permission_revoked`, `bounds_exceeded`, and `capture_unavailable`.

**Patterns to follow:**
- `.opencode/skills/ce-agent-native-architecture/references/mcp-tool-design.md`
- MCP tools specification.

**Test scenarios:**
- Happy path: `list_watched_panes` returns selected panes with metadata and watch status.
- Happy path: `read_pane_snapshot` returns bounded latest output for a watched pane.
- Happy path: `read_pane_events` with a cursor returns only newer events.
- Error path: reading an unwatched pane returns `pane_not_selected`.
- Error path: reading a closed or identity-mismatched pane returns a stale/closed error and no content.
- Error path: requested limit above max returns `bounds_exceeded` or truncates with explicit metadata.
- Error path: revoked pane makes future snapshot and delta reads fail with `permission_revoked`.
- Integration: multiple reads do not duplicate output when cursors are supplied.

**Verification:**
- Agent-facing MCP surface is useful, bounded, primitive, and impossible to use for unwatched panes.

- U7. **Lifecycle, privacy, and integration hardening**

**Goal:** Cover lifecycle transitions, privacy copy, documentation, and end-to-end behavior before considering v1 complete.

**Requirements:** R1, R2, R3, R5, R6, R7, R8

**Dependencies:** U3, U4, U5, U6

**Files:**
- Modify: `README.md`
- Modify: `docs/architecture/pane-watching.md`
- Modify: `docs/mcp-tools.md`
- Test: `crates/mcp-server/tests/consent_lifecycle.rs`
- Test: `crates/mcp-server/tests/tool_contract.rs`

**Approach:**
- Document that watched panes may contain sensitive terminal output and that v1 does not promise perfect secret redaction.
- Ensure debug logs do not store captured pane contents.
- Define revocation semantics: future snapshot and delta reads fail immediately after revocation. Long-running streaming watches are out of scope for v1.
- Define pane lifecycle semantics: close, id reuse, plugin restart, sidecar restart, session detach/reattach.
- Add a manual acceptance path for running a command in one pane, watching it, and reading output through MCP.
- Document that watched output sent to an MCP client may be retained by that client/provider outside this tool's control.

**Patterns to follow:**
- Agent-native testing guidance: assert final capability and state, not exact tool-call sequence.

**Test scenarios:**
- Integration: startup with plugin and sidecar has zero watched panes.
- Integration: user selects pane A; MCP can read pane A and cannot read pane B.
- Integration: user revokes pane A; future snapshot and delta reads fail with `permission_revoked`.
- Integration: pane id reuse after close does not inherit consent.
- Integration: sidecar disconnect/reconnect does not broaden access.
- Security: debug logs avoid captured pane content.
- Security: local state/token files are user-only where the selected IPC mechanism supports permissions.
- UX: documentation explains consent, bounds, no-watch-default, and no-write-v1 behavior.

**Verification:**
- The v1 behavior is safe to demo: user selects a pane, agent reads bounded output, revocation works, and failure modes are explicit.

---

## System-Wide Impact

- **Interaction graph:** Zellij plugin observes pane metadata/content, writes consent/capture state, and MCP sidecar reads that state for agent tools.
- **Error propagation:** Plugin permission/capture errors become sidecar tool errors such as `capture_unavailable`, `permission_revoked`, or `pane_not_selected`.
- **State lifecycle risks:** Pane id reuse, stale consent, plugin restart, sidecar restart, and disconnects must fail closed.
- **API surface parity:** User-visible watch state in Zellij must match what MCP exposes; no hidden MCP-only watches.
- **Integration coverage:** Unit tests cover buffers/protocol/state; integration tests cover consent lifecycle and MCP tool contracts.
- **Unchanged invariants:** V1 does not write to panes, does not watch all panes, and does not expose environment variables by default.

---

## Alternative Approaches Considered

- Sidecar MCP only: rejected because scraping Zellij externally makes consent and user-visible selection weaker.
- Zellij plugin only: rejected because MCP compatibility and agent tool schemas fit better in a normal host sidecar than inside WASM plugin constraints.
- TypeScript MCP sidecar: viable and faster for MCP SDK iteration, but not chosen for v1 because Rust allows shared protocol types with the Zellij plugin and simpler single-toolchain distribution.
- Event streaming first: deferred because polling/delta reads need fewer assumptions and establish the capture/bounds model first.

---

## Success Metrics

- A user can select a pane in Zellij and have an MCP client read recent output from only that pane.
- Startup and reconnect states expose zero panes until explicit selection.
- Revocation stops future snapshot and delta reads immediately.
- Large output is bounded and reports truncation rather than flooding the agent.
- The agent no longer needs copy/pasted build/test logs for watched panes.
- From a configured development checkout, a user can run the plugin/sidecar demo and have an agent read a watched pane in under five minutes.

---

## Risk Analysis & Mitigation

| Risk | Likelihood | Impact | Mitigation |
|------|------------|--------|------------|
| Zellij APIs do not expose enough stable pane identity | Medium | High | Use compound identity from all available metadata; fail closed on uncertainty. |
| Plugin-to-sidecar IPC is harder under WASI constraints | Medium | High | U0 must prove and document one IPC path before full implementation proceeds. |
| Terminal output leaks secrets | Medium | High | Require explicit pane selection, future-only default, no persistent consent, bounded retention, clear consent copy. |
| Agent receives too much noisy output | High | Medium | Use bounded buffers, cursors, normalized text, and explicit truncation metadata. |
| Sidecar state diverges from plugin consent | Medium | High | Plugin is source of truth; sidecar fails closed without fresh valid state. |
| MCP client compatibility varies | Medium | Medium | Use stdio transport and return text content plus structured data. |

---

## Phased Delivery

### Phase 0: Feasibility validation

- U0. IPC and capture feasibility spike

### Phase 1: Contract and state foundation

- U1. Project scaffold and architecture docs
- U2. Shared protocol, pane identity, and bounded buffer model

### Phase 2: Zellij consent and capture

- U3. Zellij plugin pane discovery and consent UI
- U4. Zellij pane capture and local state publication

### Phase 3: Agent-facing MCP surface

- U5. MCP sidecar transport, auth, and store reader
- U6. Primitive MCP tools and resources

### Phase 4: Hardening and demo readiness

- U7. Lifecycle, privacy, and integration hardening

---

## Documentation / Operational Notes

- `README.md` should explain setup, v1 safety model, and manual demo flow.
- `docs/architecture/pane-watching.md` should document consent state, plugin/sidecar boundary, IPC choice, and failure modes.
- `docs/mcp-tools.md` should document tool contracts, limits, cursor semantics, and error taxonomy.
- Avoid logging captured terminal output by default.
- Keep examples focused on harmless build/test output, not secrets or shell history.

---

## Sources & References

- Zellij plugin docs: <https://zellij.dev/documentation/plugins>
- Zellij plugin API: <https://zellij.dev/documentation/plugin-api>
- Zellij permissions: <https://zellij.dev/documentation/plugin-api-permissions.html>
- Zellij plugin events: <https://zellij.dev/documentation/plugin-api-events.html>
- Zellij plugin commands: <https://zellij.dev/documentation/plugin-api-commands.html>
- Zellij plugin pipes: <https://zellij.dev/documentation/plugin-pipes.html>
- MCP tools spec: <https://modelcontextprotocol.io/specification/2025-11-25/server/tools.md>
- MCP transports spec: <https://modelcontextprotocol.io/specification/2025-11-25/basic/transports.md>
- MCP Rust SDK: <https://github.com/modelcontextprotocol/rust-sdk>
- Local learning: `.opencode/skills/ce-agent-native-architecture/references/mcp-tool-design.md`
- Local learning: `.opencode/skills/ce-agent-native-architecture/references/shared-workspace-architecture.md`
- Local learning: `.opencode/skills/ce-agent-native-architecture/references/dynamic-context-injection.md`
