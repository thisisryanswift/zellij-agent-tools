# IPC and Capture Feasibility Spike

Ticket: `zm-9bxz`
Plan unit: U0

## Goal

Prove the smallest useful hybrid path before building production structure:

1. A Zellij plugin observes one user-selected/current pane.
2. The plugin captures bounded visible output.
3. The plugin publishes that output through a local bridge.
4. A sidecar reads the bridge and refuses stale or unsafe state.

## Candidate Tested First

Use a sidecar-initialized local JSONL state file under a user-provided state directory:

- Plugin receives `state_dir` in its Zellij plugin configuration and appends rendered viewport snapshots to `<state_dir>/captures.jsonl`.
- Sidecar has a temporary `init` command that creates the directory/file with private permissions.
- Sidecar has a temporary `read` command that checks directory/file permissions, checks freshness, and prints the newest lines.

This is intentionally not the final protocol. It tests whether the WASI Zellij plugin can write host-visible state that a separate local process can read.

## Temporary Commands

```bash
rustc crates/mcp-server/src/main.rs -o /tmp/zellij-mcp-spike-sidecar
/tmp/zellij-mcp-spike-sidecar init /tmp/zellij-mcp-spike
/tmp/zellij-mcp-spike-sidecar read /tmp/zellij-mcp-spike 20
```

Plugin build command:

```bash
cargo build -p zellij-mcp-spike-plugin --target wasm32-wasip1
```

Plugin launch attempt:

```bash
cargo run -p zellij-mcp-spike-sidecar -- init /tmp/zellij-mcp-spike-live
zellij action launch-plugin --floating --skip-plugin-cache --configuration "state_dir=/tmp/zellij-mcp-spike-live" "file:$PWD/target/wasm32-wasip1/debug/zellij_mcp_spike_plugin.wasm"
cargo run -p zellij-mcp-spike-sidecar -- read /tmp/zellij-mcp-spike-live 5
```

Updated launch command after switching to the current Cargo artifact name and `/host` mount:

```bash
cargo run -p zellij-mcp-spike-sidecar -- init target/zellij-mcp-spike-live
zellij action launch-plugin --floating --skip-plugin-cache --configuration "state_dir=/host/target/zellij-mcp-spike-live" "file:$PWD/target/wasm32-wasip1/debug/zellij-mcp-spike-plugin.wasm"
cargo run -p zellij-mcp-spike-sidecar -- read target/zellij-mcp-spike-live 5
```

## Acceptance Checks

- Happy path: selected/current pane output reaches the sidecar through the candidate IPC path.
- Revocation/stop path: if the plugin stops writing, sidecar reads fail once state is stale.
- Stale state: sidecar rejects capture files older than 10 seconds.
- Security: sidecar refuses world/group-readable state paths on Unix.

## Early Decision

Start with file IPC because it is boring, inspectable, and easy for agents and humans to debug. If Zellij WASI file access cannot safely write to `/tmp` or another user-private path, switch the next spike candidate to Zellij pipes rather than weakening the consent model.

## Version Finding

The pane-content capture APIs are not available in `zellij-tile 0.43.1`:

- `PermissionType::ReadPaneContents` is missing.
- `EventType::PaneRenderReport` is missing.
- `Event::PaneRenderReport` is missing.

The spike plugin compiles and runs with `zellij-tile 0.44.1` and Zellij `0.44.1`, so the likely minimum Zellij runtime for the planned plugin-capture architecture is Zellij `0.44.x`.

The current Rust `wasm32-wasip1` top-level artifact initially did not export `_start`, which Zellij `0.44.1` requires. Adding `.cargo/config.toml` with `-C link-arg=--export=_start` makes `target/wasm32-wasip1/debug/zellij-mcp-spike-plugin.wasm` export `_start`, `load`, `update`, `render`, `pipe`, and `plugin_version`.

## Known Limitations

- The plugin currently watches the focused terminal pane it sees, not a polished user-selected pane. This is acceptable for the spike only.
- `PaneRenderReport` is rendered-state capture, not guaranteed append-only log capture. Fast-scrolling output can be missed unless later research finds a loss-aware event stream.
- The plugin cannot reliably enforce Unix file permissions from WASM in this draft. The sidecar initializes and validates permissions; if the plugin creates files directly with unsafe permissions, the sidecar must refuse them.
- This is not a real MCP server yet. The temporary sidecar command proves the process boundary before MCP tool contracts are added.
- The visible floating plugin UI can be confusing during manual testing because permission prompts and floating-pane focus interact awkwardly. Production UX should use an explicit consent/control surface that does not steal terminal input unexpectedly.

## Recommendation

Proceed with file IPC for v1. The Zellij plugin can append bounded pane viewport snapshots to a sidecar-initialized private state file, and the sidecar can read fresh records while rejecting stale or unsafe state.

Do not build production UX directly from the spike's floating-pane behavior. The next implementation unit should separate permission/control UI from capture, ensure the plugin writes an immediate first capture after permission is granted, and provide an obvious stop/revoke path.

## Verification Log

### Sidecar compile and happy-path read

Command run:

```bash
rustc crates/mcp-server/src/main.rs -o /tmp/zellij-mcp-spike-sidecar
rm -rf /tmp/zellij-mcp-spike-test
/tmp/zellij-mcp-spike-sidecar init /tmp/zellij-mcp-spike-test
now=$(date +%s)
printf '{"seq":1,"captured_at":%s,"pane_id":"Terminal(1)","text":"build failed"}\n' "$now" >> /tmp/zellij-mcp-spike-test/captures.jsonl
/tmp/zellij-mcp-spike-sidecar read /tmp/zellij-mcp-spike-test 1
```

Result: sidecar compiled and printed the newest JSONL capture line.

### Private-file enforcement

Command run:

```bash
chmod 0644 /tmp/zellij-mcp-spike-test/captures.jsonl
/tmp/zellij-mcp-spike-sidecar read /tmp/zellij-mcp-spike-test 1
```

Result: sidecar rejected the capture file with `PermissionDenied` because mode `0644` is not private.

### Stale-state enforcement

Command run:

```bash
old=$(($(date +%s)-60))
printf '{"seq":1,"captured_at":%s,"pane_id":"Terminal(1)","text":"old"}\n' "$old" > /tmp/zellij-mcp-spike-test/captures.jsonl
/tmp/zellij-mcp-spike-sidecar read /tmp/zellij-mcp-spike-test 1
```

Result: sidecar rejected the capture file with `TimedOut` because the newest record's `captured_at` value was older than the 10-second freshness window.

### Future-timestamp rejection

Command run:

```bash
future=$(($(date +%s)+60))
printf '{"seq":1,"captured_at":%s,"pane_id":"Terminal(1)","text":"future"}\n' "$future" > /tmp/zellij-mcp-spike-test/captures.jsonl
/tmp/zellij-mcp-spike-sidecar read /tmp/zellij-mcp-spike-test 1
```

Result: sidecar rejected the capture record because its timestamp was too far in the future.

### Plugin-to-sidecar capture path

Command run:

```bash
cargo fmt -p zellij-mcp-spike-plugin
cargo build -p zellij-mcp-spike-plugin --target wasm32-wasip1
rm -rf target/zellij-mcp-spike-live
cargo run -p zellij-mcp-spike-sidecar -- init target/zellij-mcp-spike-live
zellij action launch-plugin --floating --skip-plugin-cache --configuration "state_dir=/host/target/zellij-mcp-spike-live" "file:$PWD/target/wasm32-wasip1/debug/zellij-mcp-spike-plugin.wasm"
cargo run -p zellij-mcp-spike-sidecar -- read target/zellij-mcp-spike-live 5
```

Result: after the user approved Zellij permissions, the plugin appended fresh JSONL capture records for `terminal_0`, and the sidecar printed records like:

```json
{"seq":245,"captured_at":1777229308,"pane_id":"terminal_0","text":"..."}
```

The capture file path was `target/zellij-mcp-spike-live/captures.jsonl` on the host and `/host/target/zellij-mcp-spike-live/captures.jsonl` from the plugin.

### Stop/stale behavior with real capture file

Command run after stopping the plugin:

```bash
sleep 11
cargo run -p zellij-mcp-spike-sidecar -- read target/zellij-mcp-spike-live 1
```

Result: sidecar rejected the stopped plugin state with `TimedOut` because the newest real capture record was older than the 10-second freshness window.

### CLI fallback observation

Local Zellij `0.43.1` can dump the focused pane with:

```bash
zellij action dump-screen /tmp/zellij-mcp-focused-screen.txt
```

That command successfully wrote focused-pane output in this session. However, this is a sidecar/CLI fallback path, not the planned hybrid plugin consent model. It may be useful as a fallback or separate v0, but it does not prove plugin-owned consent/capture.
