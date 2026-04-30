---
id: zm-pqdl
status: closed
deps: []
links: []
created: 2026-04-28T17:08:50Z
type: bug
priority: 0
assignee: Ryan Swift
parent: zm-17ly
---
# Fix MCP pane references for client compatibility

Dogfooding showed OpenCode exposes read_pane_snapshot without a usable pane argument and list_watched_panes only gives terse text. Agents need a text-visible pane reference and read tools that accept that reference without requiring raw PaneIdentity JSON.

## Acceptance Criteria

list_watched_panes text includes copyable pane_ref values and enough pane metadata for an agent to choose the right pane; read_pane_snapshot and read_pane_events accept pane_ref or another simple schema that OpenCode exposes correctly; existing strict PaneIdentity reads remain safe or are replaced with equivalent validation; mcp_transport and tool_contract tests cover the client-compatible schema and text fallback; dogfood path can list then read a watched pane from OpenCode tools without manual JSON copying.

