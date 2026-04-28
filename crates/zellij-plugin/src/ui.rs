use crate::state::{ConsentState, PermissionUiState, SidecarUiState};
use zellij_mcp_shared::WatchState;

pub fn render(state: &ConsentState, state_dir: &str) {
    println!("zellij-mcp pane watching");
    println!("read-only status pane; run commands from a terminal pane");
    println!("permissions: {}", permission_label(state.permission));
    println!("sidecar: {}", sidecar_label(state.sidecar));
    println!("state dir: {state_dir}");
    println!("watched panes: {}", state.watched_count());
    println!();

    if let Some(prompt) = state.pending_prompt() {
        println!("Agent requests pane watch");
        println!("{}", prompt.label);
        println!("This pane output will be readable by the local MCP client.");
        println!("y: approve | n/Esc: deny");
        return;
    }

    if state.panes().is_empty() {
        println!("No terminal panes available.");
    } else {
        println!("Control from a terminal pane:");
        println!("zellij action pipe --name zellij-mcp-watch-focused -- ok");
        println!("zellij action pipe --name zellij-mcp-unwatch-focused -- ok");
        println!();
        for (index, pane) in state.panes().iter().enumerate() {
            let selector = if index == state.selected_index() {
                ">"
            } else {
                " "
            };
            let focused = if pane.focused { " focused" } else { "" };
            println!(
                "{} [{}] {}{}",
                selector,
                watch_label(state.watch_state(&pane.identity)),
                pane.label(),
                focused
            );
        }
    }

    if let Some(notice) = &state.notice {
        println!();
        println!("{notice}");
    }
}

fn permission_label(permission: PermissionUiState) -> &'static str {
    match permission {
        PermissionUiState::Pending => "pending",
        PermissionUiState::Granted => "granted",
        PermissionUiState::Denied => "denied",
    }
}

fn sidecar_label(sidecar: SidecarUiState) -> &'static str {
    match sidecar {
        SidecarUiState::Unknown => "unknown",
        SidecarUiState::Connected => "connected",
        SidecarUiState::Disconnected => "disconnected",
    }
}

fn watch_label(state: WatchState) -> &'static str {
    match state {
        WatchState::Unwatched => "unwatched",
        WatchState::Watched => "watched",
        WatchState::Revoked => "revoked",
        WatchState::Stale => "stale",
        WatchState::Suspended => "suspended",
    }
}
