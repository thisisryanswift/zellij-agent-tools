use crate::state::{ConsentState, PaneRow, PermissionUiState};
use zellij_mcp_shared::WatchState;

pub fn render(state: &ConsentState, session_id: &str, state_dir: &str) {
    println!("zellij-mcp");
    println!(
        "{}  {}  panes {}  watched {}",
        status_chip("perm", permission_label(state.permission)),
        status_chip("sync", "publishing"),
        state.panes().len(),
        state.watched_count()
    );
    println!("session {session_id}  (current Zellij session only)");
    println!("state  {state_dir}");
    println!();

    if state.pending_prompt().is_some() {
        render_request(state);
    } else {
        render_dashboard(state);
    }

    render_notice(state);
}

fn render_dashboard(state: &ConsentState) {
    println!("PANES  current session only");
    if state.panes().is_empty() {
        println!("  No terminal panes reported by Zellij yet.");
        println!();
        println!("  Open a terminal pane or wait for the next pane update.");
        render_keybar(
            "j/k select",
            "w watch",
            "u unwatch",
            "pipe commands still work",
        );
        return;
    }

    for (index, pane) in state.panes().iter().enumerate() {
        println!("{}", pane_row(state, index, pane));
        if index == state.selected_index() {
            for detail in pane_details(state, pane) {
                println!("  │ {detail}");
            }
        }
    }

    render_keybar(
        "j/k select",
        "w watch",
        "u unwatch",
        "focus pane for shell input",
    );
}

fn render_request(state: &ConsentState) {
    let Some(prompt) = state.pending_prompt() else {
        return;
    };

    println!("REQUEST");
    let requester = prompt.requester.as_deref().unwrap_or("local MCP client");
    println!(
        "  {} is asking to read future output from a pane.",
        compact(requester, 48)
    );
    if let Some(request_id) = &prompt.request_id {
        println!("  id       {}", compact(request_id, 64));
    }
    if let Some(target_label) = &prompt.target_label {
        println!("  target   {}", compact(target_label, 72));
    } else {
        println!("  target   choose a pane below");
    }
    println!("  note     {}", compact(&prompt.label, 72));
    println!("  caution  future output only; no secret redaction; MCP client may retain reads");
    println!();

    if prompt.identity.is_none() {
        println!("CHOOSE PANE");
        for (index, pane) in state.panes().iter().enumerate() {
            println!("{}", pane_row(state, index, pane));
        }
        render_keybar("j/k select", "y approve", "n deny", "Esc cancel");
    } else {
        render_keybar("y approve", "n deny", "Esc cancel", "");
    }
}

fn render_notice(state: &ConsentState) {
    if let Some(notice) = &state.notice {
        println!();
        println!("NOTICE");
        println!("  {}", compact(notice, 76));
    }
}

fn pane_row(state: &ConsentState, index: usize, pane: &PaneRow) -> String {
    let selected = if index == state.selected_index() {
        ">"
    } else {
        " "
    };
    let state_label = watch_icon(state.watch_state(&pane.identity));
    let title = compact(&pane.title, 28);
    let command = compact(pane.command.as_deref().unwrap_or("unknown"), 18);
    format!(
        "{selected} {state_label} tab {:<2} pane {:<2} {:<28} {}",
        pane.identity.tab_id, pane.identity.pane_id, title, command
    )
}

fn pane_details(state: &ConsentState, pane: &PaneRow) -> Vec<String> {
    vec![
        format!("title   {}", compact(&pane.title, 58)),
        format!(
            "command {}",
            compact(pane.command.as_deref().unwrap_or("unknown"), 58)
        ),
        format!(
            "cwd     {}",
            compact(pane.cwd.as_deref().unwrap_or("unknown"), 58)
        ),
        format!("state   {}", watch_label(state.watch_state(&pane.identity))),
        format!("focus   {}", if pane.focused { "yes" } else { "no" }),
    ]
}

fn render_keybar(first: &str, second: &str, third: &str, fourth: &str) {
    println!();
    let mut keys = vec![first, second, third]
        .into_iter()
        .filter(|value| !value.is_empty())
        .collect::<Vec<_>>();
    if !fourth.is_empty() {
        keys.push(fourth);
    }
    println!("KEYS  {}", keys.join("  |  "));
}

fn status_chip(name: &str, value: &str) -> String {
    format!("[{name}: {value}]")
}

fn permission_label(permission: PermissionUiState) -> &'static str {
    match permission {
        PermissionUiState::Pending => "pending",
        PermissionUiState::Granted => "granted",
        PermissionUiState::Denied => "denied",
    }
}

fn watch_icon(state: WatchState) -> &'static str {
    match state {
        WatchState::Unwatched => "○",
        WatchState::Watched => "●",
        WatchState::Revoked => "×",
        WatchState::Stale => "!",
        WatchState::Suspended => "~",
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

fn compact(value: &str, limit: usize) -> String {
    let value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if value.chars().count() <= limit {
        return value;
    }

    let mut compacted = value
        .chars()
        .take(limit.saturating_sub(3))
        .collect::<String>();
    compacted.push_str("...");
    compacted
}
