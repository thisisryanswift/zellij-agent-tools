# MCP Tool Boundaries

The MCP sidecar exposes primitive tools for panes the user has already chosen to watch in Zellij. Tools report state; they do not decide what is important, diagnose failures, or control the terminal.

The configured MCP client/agent is trusted to receive watched output the user explicitly shared. Once returned through MCP, that client may log, cache, summarize, or retain the text outside this process. The plugin UI must make that sharing boundary visible before consent is granted.

V1 does not promise automatic secret redaction. Users should only watch panes whose bounded rendered output they are comfortable sharing with the configured MCP client.

## V1 Tool Shape

Primitive tools:

- `list_watched_panes`: list panes currently shared by the user, including a text-visible `pane_ref` for each pane.
- `read_pane_snapshot`: read a bounded current snapshot for one watched pane using `pane_ref` or the full pane identity.
- `read_pane_events`: read coalesced line-oriented output after a cursor for one watched pane using `pane_ref` or the full pane identity.
- `get_watch_status`: explain whether the plugin and sidecar are synchronized and fresh, including permission state, pane count, and watched count even when no panes are watched.
- `get_watch_request_status`: report whether the latest agent-requested watch is absent, pending, approved, denied, expired, revoked, or stale.
- `request_watch`: ask the plugin to prompt the user to choose and approve a pane. If `tab_id` and `pane_id` are both provided, the prompt targets that known pane; if both are omitted, Zellij shows a pane picker. Optional `requester` metadata identifies the MCP client/agent separately from the untrusted freeform note.

The current implementation exposes these through a Rust tool service, matching sidecar CLI commands, and an MCP stdio server mode: `zellij-mcp-sidecar serve <state-dir>`. MCP tool calls use the same primitive semantics and structured outputs as the Rust service. The stdio server reads its token from `ZELLIJ_MCP_TOKEN` rather than argv.

MCP clients should prefer the `pane_ref` returned by `list_watched_panes` when calling `read_pane_snapshot` or `read_pane_events`. The full pane identity remains available in structured output for clients that preserve nested objects, but `pane_ref` is the compatibility path for clients that only expose simple string arguments reliably.

MCP clients should poll `get_watch_request_status` after calling `request_watch`. V1 does not emit request-decision notifications because MCP has no standard "tool result changed" notification, and logging notifications are not a reliable client wake-up path across ToolHive/OpenCode. A future transport/client integration can add async notifications while preserving this polling fallback.

## Access Rules

Every read tool must verify:

- The local client presents the per-session sidecar capability token.
- The pane is watched.
- Consent is current and has not been revoked.
- Plugin state is valid for the operation. `get_watch_status` and doctor enforce freshness; read/list tools accept the last valid watched status because hidden plugin panes may not emit timer heartbeats continuously.
- Pane identity still matches the watched pane.
- The response is bounded by size and retention limits.

If any check fails, the tool returns a clear error instead of partial or best-effort output.

## Tool Errors

Tool-level errors are explicit and user-correctable where possible:

- `Unauthorized`: missing or invalid per-session token.
- `CaptureUnavailable`: plugin has not synced readiness or capture state yet.
- `CaptureStale`: plugin readiness is stale for status/doctor checks, or a pane is suspended/stale for reads.
- `PaneNotSelected`: requested pane is not watched.
- `PaneIdentityMismatch`: raw pane id exists in state but the compound identity does not match.
- `PermissionRevoked`: user revoked the pane watch.
- `StaleCursor`: requested cursor is older than retained output; use the returned newest/oldest metadata to recover with a fresh snapshot.
- `BoundsExceeded`: requested line limit exceeds the sidecar maximum.
- `RequestPending`: a watch request is already pending; approve, deny, or let it expire before creating another.
- `StoreInvalid`: local state is malformed or unsafe to trust.

Read outputs include human-readable `content` plus structured data containing pane identity, cursor, capture timestamp, buffer stats, and normalized lines. `read_pane_snapshot` reconstructs a bounded latest view from retained post-consent output. `read_pane_events` returns coalesced line-oriented deltas; prompt redraws and same-row typing are intentionally filtered where possible because capture is based on rendered viewport reports, not an append-only terminal stream. `list_watched_panes` includes both structured pane identity and text content with a copyable `pane_ref`, tab ID, pane ID, watch state, and buffer stats so agents can read panes even when the MCP client hides structured content.

Errors should not include raw captured output. They should contain enough metadata to recover or explain the failure without leaking terminal content.

## Metadata Rules

Default metadata should be conservative:

- Use command basename instead of full command where possible.
- Collapse `$HOME` in paths.
- Avoid exposing environment variables.
- Include truncation and dropped-output metadata when relevant.

## Explicit Non-Tools For V1

These are intentionally out of scope:

- `watch_all_panes`
- `send_keys`
- `write_to_pane`
- `run_command`
- `debug_build_failure`
- `summarize_logs`

Agents can reason over primitive reads. User-directed write/control tools require a separate approval model and security review.

## Lifecycle Semantics

- Startup with no plugin readiness sync returns `CaptureUnavailable`; no panes are listed.
- A live plugin with zero watched panes returns fresh `get_watch_status` with `watched_count: 0`; read/list tools still expose no pane output until a pane is watched.
- Plugin restart resets ephemeral consent to zero watched panes and clears the capture store for that plugin instance.
- Sidecar restart does not regain access unless fresh plugin state and the token are present.
- Revoked panes return `PermissionRevoked` for future snapshot and event reads.
- Closed/stale panes return `CaptureStale` or `PaneIdentityMismatch` depending on what the plugin published.
- Agent-requested watches write a separate request lifecycle record so clients do not infer user intent from capture availability.
- Clients learn request decisions by polling `get_watch_request_status`; absence of async MCP notifications is intentional in v1.
- Pending agent-requested watches are immutable: a new request cannot silently replace the request currently shown in Zellij.
- User-initiated focused-pane watch commands grant read access immediately because the explicit user action is approval.
- Agent-requested watches open an in-plugin confirmation prompt before granting read access. Requests may target a known tab/pane pair or omit the target so the user chooses from the current Zellij pane list. If key focus is unreliable, the same pending request can be approved or denied with `zellij-mcp-approve-request` or `zellij-mcp-deny-request` pipe commands. Target the plugin URL and matching plugin configuration when piping to a hidden plugin pane; an untargeted broadcast pipe may not reach it reliably.
- Request prompts auto-show the plugin and completed decisions hide it after status/watch state is published. The dashboard can still be shown manually for controller/status use.
- Requester metadata is display context, not authorization; the per-session token and Zellij approval remain the access controls.
- Pane ID reuse does not inherit consent unless the full compound identity matches.
