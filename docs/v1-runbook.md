# V1 Runbook

This runbook describes the repeatable v1 path for running `zellij-agent-tools` as a user-directed pane observation bridge for coding agents. The v1 crate, binary, and pipe names still use the `zellij-mcp-*` prefix for compatibility.

## V1 Definition

V1 is ready when an MCP client can:

- Ask the user to approve reading one specific Zellij terminal pane.
- Read bounded rendered output from approved panes only.
- Observe approval, denial, stale, and revoked request states.
- Stop reading after the user revokes access.
- Fail closed when state is missing, stale, unauthorized, unsafe, or identity-mismatched.

V1 intentionally does not provide terminal control tools. Agents cannot send keys, write text, run commands, or watch all panes through this MCP server.

## Build And Verify

Run the targeted checks:

```bash
cargo test -p zellij-mcp-plugin --lib
cargo test -p zellij-mcp-sidecar
cargo test -p zellij-mcp-shared
cargo build -p zellij-mcp-plugin --target wasm32-wasip1
```

Use Zellij `0.44.x+`; older versions do not provide the pane content APIs this plugin needs.

## Start A Session

Initialize a fresh state directory for each session:

```bash
STATE_DIR="$PWD/target/zellij-mcp-live-$(date +%s)"
cargo run -p zellij-mcp-sidecar -- init "$STATE_DIR"
```

Keep the printed token private. The token authorizes access to watched pane output for that state directory only.

Launch the plugin in the same Zellij session. Zellij mounts the launch working directory at `/host` inside the plugin, so pass the state directory as a `/host/...` path relative to the repository root:

```bash
zellij action launch-plugin \
  --skip-plugin-cache \
  --configuration "session_id=acceptance,state_dir=/host/target/$(basename "$STATE_DIR")" \
  "file:$PWD/target/wasm32-wasip1/debug/zellij-mcp-plugin.wasm"
```

Use `launch-plugin` with a `file:` URL. Do not use `new-pane --plugin /absolute/path.wasm`; Zellij treats that as an unresolved plugin alias and creates a blank pane.

Approve the native Zellij permission prompt if it appears. This is separate from approving a pane watch.

## Check Readiness

Run the doctor command:

```bash
ZELLIJ_MCP_TOKEN=<token> cargo run -p zellij-mcp-sidecar -- doctor "$STATE_DIR"
```

Doctor statuses:

- `pass`: state permissions, token, parseable capture store, and fresh plugin readiness sync are usable.
- `warn`: setup is structurally valid, but the plugin has not published fresh readiness state yet.
- `fail`: token, permissions, stale state, or malformed state must be fixed before use.

The doctor report does not include captured pane content.

## Configure An MCP Client

Configure the MCP client to run:

```bash
ZELLIJ_MCP_TOKEN=<token> cargo run -p zellij-mcp-sidecar -- serve <state-dir>
```

Pass the state directory as an argument and the token through `ZELLIJ_MCP_TOKEN`. Do not pass the token as an argv argument, hard-code it in shared config, or reuse it across state directories.

Generic MCP config shape:

```json
{
  "mcpServers": {
    "zellij-mcp": {
      "command": "cargo",
      "args": [
        "run",
        "-p",
        "zellij-mcp-sidecar",
        "--",
        "serve",
        "<absolute-state-dir>"
      ],
      "env": {
        "ZELLIJ_MCP_TOKEN": "<token>"
      }
    }
  }
}
```

For installed binaries, replace the `cargo run ... -- serve` command with the installed `zellij-mcp-sidecar serve <state-dir>` command.

## Configure Through ToolHive

ToolHive can manage the sidecar as a containerized MCP workload and expose it to OpenCode or other registered clients.

Build the sidecar image from this checkout:

```bash
podman build -f Containerfile.sidecar -t zellij-mcp-sidecar:local .
```

Run the workload with the initialized state directory mounted into the container:

```bash
thv run \
  --name zellij-mcp \
  --group default \
  --transport stdio \
  --permission-profile none \
  -e ZELLIJ_MCP_TOKEN=<token> \
  -v <absolute-state-dir>:/state \
  zellij-mcp-sidecar:local -- serve /state
```

Register OpenCode for the `default` group:

```bash
thv client register opencode --group default
```

Verify ToolHive can see the tools:

```bash
thv list
thv status zellij-mcp
thv mcp list tools --server http://127.0.0.1:<port>/mcp --transport streamable-http
```

Restart OpenCode after registration so it reloads the generated MCP config.

## Acceptance Test

Create a target pane:

```bash
zellij action new-pane --name acceptance-pane -- bash -lc 'printf "acceptance ready\n"; exec bash'
zellij action list-panes --json
```

Use MCP `request_watch` with the target pane's `tab_id` and `pane_id`, or omit both so the user chooses in Zellij. The MCP client may include `requester` metadata such as `OpenCode`; the plugin shows this separately from the untrusted agent note. The plugin auto-shows a zellij-mcp watch prompt. Focus the plugin pane, use `j/k` if pane selection is needed, and press `y` to approve or `n` to deny. If key focus is unreliable, approve or deny the pending request with a targeted pipe:

```bash
zellij action pipe \
  --plugin "file:$PWD/target/wasm32-wasip1/debug/zellij-mcp-plugin.wasm" \
  --plugin-configuration "session_id=acceptance,state_dir=/host/target/$(basename "$STATE_DIR")" \
  --name zellij-mcp-approve-request -- ok
```

Use `--name zellij-mcp-deny-request` to deny instead. Target the plugin URL and configuration; an untargeted broadcast pipe may not reach a hidden plugin pane reliably. After a completed decision, the plugin hides itself again.

For user-initiated sharing, focus the plugin controller dashboard, select a pane with `j/k`, and press `w`; press `u` to revoke the selected pane. You can also focus the terminal pane and run `zellij action pipe --name zellij-mcp-watch-focused -- ok`. These watch the selected or focused pane immediately because the explicit user action is approval; the prompt flow is only required for agent-requested watches.

The dashboard lists panes from the current Zellij session only. Other Zellij windows may be attached to separate sessions; run `zellij list-sessions` to inspect them and launch/attach the plugin in the session you want to share from.

After approval, verify:

- `get_watch_request_status` returns `Approved`.
- The target pane title starts with `WATCHED |`.
- `list_watched_panes` returns exactly the approved pane and includes a copyable `pane_ref` in text and structured output.

Produce fresh output after approval because capture is render-report driven:

```bash
zellij action focus-pane-id terminal_<pane-id>
printf 'postwatch capture check\n'
```

Then verify:

- `read_pane_snapshot` with the returned `pane_ref` returns the post-approval output.
- `read_pane_events` with the returned `pane_ref` returns bounded, coalesced line-oriented output after the requested cursor. Same-row typing/prompt redraws are filtered where possible, but the source is still rendered viewport reports rather than a guaranteed terminal byte stream.

Revoke access:

```bash
zellij action focus-pane-id terminal_<pane-id>
zellij action pipe --name zellij-mcp-unwatch-focused -- ok
```

If the plugin is hidden, use a targeted pipe with the same `--plugin` and `--plugin-configuration` arguments shown above and `--name zellij-mcp-unwatch-focused`.

After revocation, verify:

- `get_watch_request_status` returns `Revoked` for the latest request.
- `list_watched_panes` returns zero panes.
- The target pane title loses the `WATCHED |` prefix.
- Reads for the old pane identity fail closed or report a non-readable revoked state.

## Tool Inventory

V1 exposes primitive tools only:

- `request_watch`
- `get_watch_request_status`
- `get_watch_status`
- `list_watched_panes`
- `read_pane_snapshot`
- `read_pane_events`

There are no semantic workflow tools such as `debug_build_failure`, and no terminal-control tools such as `send_keys` or `run_command`.

## Threat Model

This MCP server is a cooperative consent path, not a sandbox against arbitrary local shell access.

The v1 boundary assumes:

- The configured MCP client is trusted to receive output from panes the user explicitly approved.
- Same-UID local processes that can read the state directory, token, or Zellij socket are outside the hard security boundary.
- Agents with unrestricted shell access may bypass this MCP by calling the Zellij CLI directly unless separately sandboxed or denied.

Use OS or agent-level controls if you need a hard boundary:

- Run agents under a separate Unix user.
- Deny access to the Zellij socket and `zellij` CLI.
- Use a container or sandbox without the Zellij runtime directory.
- Configure command allow/deny lists in the agent framework.

## Known V1 Limitations

- Capture is rendered viewport based, not a guaranteed append-only terminal log.
- Existing scrollback is not shared silently.
- The local capture file is periodically compacted to the latest 1024 JSONL records; MCP clients may retain returned output outside this process.
- No automatic secret redaction is performed.
- Native plugin binary tests are not supported; use plugin library tests plus the WASI build.
- Human approval is required for native Zellij permission prompts and agent-requested zellij-mcp watch prompts. User-initiated focused-pane sharing treats the explicit user action as approval.
