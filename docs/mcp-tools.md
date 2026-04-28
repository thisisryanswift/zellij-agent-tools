# MCP Tool Boundaries

The MCP sidecar exposes primitive tools for panes the user has already chosen to watch in Zellij. Tools report state; they do not decide what is important, diagnose failures, or control the terminal.

The configured MCP client/agent is trusted to receive watched output the user explicitly shared. Once returned through MCP, that client may log, cache, summarize, or retain the text outside this process. The plugin UI must make that sharing boundary visible before consent is granted.

V1 does not promise automatic secret redaction. Users should only watch panes whose bounded rendered output they are comfortable sharing with the configured MCP client.

## V1 Tool Shape

Primitive tools:

- `list_watched_panes`: list panes currently shared by the user.
- `read_pane_snapshot`: read a bounded current snapshot for one watched pane.
- `read_pane_events`: read output after a cursor for one watched pane.
- `get_watch_status`: explain whether the plugin and sidecar are synchronized and fresh.
- `get_watch_request_status`: report whether the latest agent-requested watch is pending, approved, denied, expired, revoked, or stale.
- `request_watch`: ask the plugin to prompt the user to approve watching a pane.

The current implementation exposes these through a Rust tool service, matching sidecar CLI commands, and an MCP stdio server mode: `zellij-mcp-sidecar serve <state-dir>`. MCP tool calls use the same primitive semantics and structured outputs as the Rust service. The stdio server reads its token from `ZELLIJ_MCP_TOKEN` rather than argv.

## Access Rules

Every read tool must verify:

- The local client presents the per-session sidecar capability token.
- The pane is watched.
- Consent is current and has not been revoked.
- Plugin state is fresh.
- Pane identity still matches the watched pane.
- The response is bounded by size and retention limits.

If any check fails, the tool returns a clear error instead of partial or best-effort output.

## Tool Errors

Tool-level errors are explicit and user-correctable where possible:

- `Unauthorized`: missing or invalid per-session token.
- `CaptureUnavailable`: plugin has not synced current state yet.
- `CaptureStale`: plugin state is stale or suspended.
- `PaneNotSelected`: requested pane is not watched.
- `PaneIdentityMismatch`: raw pane id exists in state but the compound identity does not match.
- `PermissionRevoked`: user revoked the pane watch.
- `BoundsExceeded`: requested line limit exceeds the sidecar maximum.
- `StoreInvalid`: local state is malformed or unsafe to trust.

Read outputs include human-readable `content` plus structured data containing pane identity, cursor, capture timestamp, buffer stats, and normalized lines.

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

- Startup with no plugin sync returns `CaptureUnavailable`; no panes are listed.
- Plugin restart resets ephemeral consent to zero watched panes.
- Sidecar restart does not regain access unless fresh plugin state and the token are present.
- Revoked panes return `PermissionRevoked` for future snapshot and event reads.
- Closed/stale panes return `CaptureStale` or `PaneIdentityMismatch` depending on what the plugin published.
- Agent-requested watches write a separate request lifecycle record so clients do not infer user intent from capture availability.
- Focused-pane watch commands open an in-plugin confirmation prompt before granting read access.
- Pane ID reuse does not inherit consent unless the full compound identity matches.
