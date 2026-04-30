# Pane Watching Architecture

## Purpose

`zellij-agent-tools` lets a coding agent inspect terminal output the user has explicitly shared from Zellij. It is an observation router, not a terminal automation system. The v1 crate, binary, and pipe names still use the `zellij-mcp-*` prefix for compatibility.

## Roles

The Zellij plugin owns user-visible control:

- Shows which panes are available to watch.
- Lets the user start and stop watches.
- Requests Zellij permissions for application-state reads, pane-content reads, CLI pipe reads, and application-state changes used to mark watched pane titles.
- Captures bounded pane output after consent is granted.
- Publishes watch and capture state to local sidecar-readable storage.

The sidecar owns agent-facing access:

- Reads only plugin-published state.
- Exposes primitive CLI/Rust service commands matching the intended MCP tool contract.
- Enforces freshness, retention, identity, and consent checks before returning output.
- Returns clear errors for unwatched, stale, closed, or identity-mismatched panes.

The shared crate owns common contracts:

- Pane identity fields.
- Watch state and consent lifecycle values.
- Capture event shape and cursor semantics.
- Error names that both plugin and sidecar agree on.

## Consent Model

No watch exists at startup, sidecar restart, or plugin reconnect. A pane becomes observable only after the user approves it in Zellij. User-initiated focused-pane sharing through a Zellij keybind or `zellij action pipe` is itself approval and immediately grants a watch for that focused terminal pane. Agent-requested watches through the sidecar still open a visible plugin confirmation prompt before read consent is granted. Revocation stops future reads by removing or invalidating the watch state the sidecar depends on.

The sidecar is not allowed to invent consent. If plugin state is missing, stale, or contradictory, the sidecar fails closed.

The sidecar also requires a per-session capability token created during state initialization. A local process without that token receives no capture content, even if it can locate the state directory.

Consent is session-local and ephemeral in v1. Plugin restart starts from zero watched panes unless a later design explicitly restores and validates session-local consent. Sidecar restart never creates or restores consent; it can only read fresh plugin-published state with a valid token.

## Capture Model

V1 captures future output after consent. Existing scrollback is not included silently because it may contain information the user did not intend to share. If later UX includes current-screen or recent-scrollback sharing, it needs a distinct user confirmation.

The current implementation uses `PaneRenderReport` as the capture source. This means v1 observes rendered viewport updates, not a guaranteed append-only terminal log. Output that scrolls past between render reports can be missed. The capture layer coalesces same-row redraws to reduce prompt-typing noise in cursor reads, while snapshots reconstruct bounded retained post-consent output from captured line events. The sidecar and MCP tools must describe this as bounded recent rendered output unless a later Zellij API provides loss-aware deltas.

Watched panes may contain secrets, credentials, tokens, personal data, or proprietary logs. V1 intentionally does not claim automatic secret detection or redaction. The safety boundary is explicit pane selection, bounded output, visible watch state, revocation, and fail-closed reads.

The plugin publishes lightweight readiness state separately from capture records so the sidecar can distinguish "plugin alive with zero watched panes" from "plugin unavailable." Hidden plugin panes may not provide a continuous timer heartbeat, so read/list tools validate the token, permission state, watched count, and capture records without requiring status recency; doctor and `get_watch_status` still enforce freshness for setup diagnostics. The plugin also publishes capture records through the file IPC path proven in the feasibility spike. From inside the plugin the state path is mounted under `/host`; on the host the same files are read by the sidecar. Capture records include pane identity, cursor metadata, buffer stats, normalized lines, and truncation/dropped-output metadata. Repeated identical rendered viewports and same-row redraws are coalesced so cursor reads do not repeatedly replay prompt typing.

Watch request decisions are also published through file-backed lifecycle state and read with `get_watch_request_status`. The v1 MCP server intentionally does not emit async request-decision notifications: MCP logging notifications are not a portable wake-up mechanism for agents, and the stdio sidecar would need a separate watcher path plus client support to make them useful. Polling remains the stable contract.

Output is bounded before it reaches the agent:

- Per-pane retention limits.
- Cursor-based delta reads.
- Snapshot size limits.
- Truncation metadata when output is dropped or clipped.
- Normalized text by default, with raw/ANSI output deferred unless explicitly bounded.
- File-backed capture retention is periodically compacted to the latest 1024 JSONL records to match the sidecar read window without rewriting the capture file on every render event.

File-backed state must be sidecar-initialized with user-only permissions. The plugin appends to existing files and compacts the capture file after publishing records; the sidecar remains responsible for refusing unsafe permissions, stale records, and missing current consent.

Captured pane content should not be written to debug logs. Errors and status messages should use structured error names and metadata, not raw terminal output.

## Identity Model

Pane IDs alone are not enough. The sidecar validates a compound identity that distinguishes a watched pane from a later pane that reused the same numeric ID. The identity includes session, tab, pane ID, a plugin-maintained generation, and a sanitized title/command fingerprint.

If a pane closes, moves, or is replaced, consent remains valid only while the compound identity still matches. A later pane with the same raw pane ID increments generation after disappearance, and a pane with a different fingerprint is treated as `PaneIdentityMismatch`, not as the previously watched pane.

## Failure Behavior

The system fails closed for:

- Missing plugin state.
- Stale plugin heartbeat or capture records.
- Unwatched panes.
- Closed panes.
- Identity mismatch.
- Revoked consent.
- Unsafe local state permissions.
- Sidecar/plugin desynchronization.

Long-running streaming watches are out of scope for v1. Revocation affects future snapshot and delta reads; there is no streaming reader to drain or cancel yet.

## Agent Companion Placement

Zellij exposes plugin-owned visibility controls that are safe for v1: `show_self(false)` unsuppresses/focuses the consent plugin in-place, and `hide_self()` suppresses it after the user completes a decision. This supports the companion workflow without allowing the MCP client or agent to rearrange panes directly.

Zellij also exposes stronger layout primitives such as focusing panes by ID, converting floating/tiled panes, and stacking panes. These are not v1 defaults because they require a reliable mapping from an MCP requester to a specific Zellij terminal pane. The current MCP request arrives through ToolHive/sidecar and does not prove which Zellij pane originated the request; requester metadata is display context, not layout authority.

V1 decision: keep placement plugin-owned and conservative. The plugin may auto-show and auto-hide itself, but it should not stack itself with an agent pane or mutate layout based on requester labels. A future placement feature would need authenticated/request-correlated requester-pane identity plus explicit user-visible behavior for multi-agent conflicts.

## Non-Goals

- No watch-all mode in v1.
- No agent writes to panes in v1.
- No hidden agent-only watch state.
- No network listener by default.
- No semantic debugging tool such as `debug_build_failure`; agents compose primitive reads themselves.
