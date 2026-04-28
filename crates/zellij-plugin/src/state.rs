use zellij_mcp_shared::{PaneIdentity, WatchRequest, WatchState};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneRow {
    pub identity: PaneIdentity,
    pub title: String,
    pub command: Option<String>,
    pub cwd: Option<String>,
    pub focused: bool,
}

impl PaneRow {
    pub fn label(&self) -> String {
        let title = sanitize_label(&self.title);
        let command = sanitize_label(self.command.as_deref().unwrap_or("unknown"));
        let cwd = sanitize_label(self.cwd.as_deref().unwrap_or("unknown cwd"));
        format!(
            "tab {} pane {} | {} | {} | {}",
            self.identity.tab_id, self.identity.pane_id, title, command, cwd
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WatchRecord {
    pub identity: PaneIdentity,
    pub state: WatchState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionUiState {
    Pending,
    Granted,
    Denied,
}

impl Default for PermissionUiState {
    fn default() -> Self {
        Self::Pending
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidecarUiState {
    Unknown,
    Connected,
    Disconnected,
}

impl Default for SidecarUiState {
    fn default() -> Self {
        Self::Unknown
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsentPrompt {
    pub identity: PaneIdentity,
    pub label: String,
}

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ConsentState {
    panes: Vec<PaneRow>,
    selected: usize,
    watches: Vec<WatchRecord>,
    pending_prompt: Option<ConsentPrompt>,
    pub permission: PermissionUiState,
    pub sidecar: SidecarUiState,
    pub notice: Option<String>,
}

impl ConsentState {
    pub fn panes(&self) -> &[PaneRow] {
        &self.panes
    }

    pub fn watches(&self) -> &[WatchRecord] {
        &self.watches
    }

    pub fn pending_prompt(&self) -> Option<&ConsentPrompt> {
        self.pending_prompt.as_ref()
    }

    pub fn selected_index(&self) -> usize {
        self.selected
    }

    pub fn selected_pane(&self) -> Option<&PaneRow> {
        self.panes.get(self.selected)
    }

    pub fn focused_pane(&self) -> Option<&PaneRow> {
        self.panes.iter().find(|pane| pane.focused)
    }

    pub fn pane_by_identity(&self, identity: &PaneIdentity) -> Option<&PaneRow> {
        self.panes.iter().find(|pane| pane.identity == *identity)
    }

    pub fn replace_panes(&mut self, panes: Vec<PaneRow>) {
        self.panes = panes;
        if self.selected >= self.panes.len() {
            self.selected = self.panes.len().saturating_sub(1);
        }
        self.mark_missing_watches_stale();
    }

    pub fn move_selection(&mut self, delta: isize) {
        if self.panes.is_empty() {
            self.selected = 0;
            return;
        }

        let len = self.panes.len() as isize;
        self.selected = (self.selected as isize + delta).rem_euclid(len) as usize;
    }

    pub fn request_watch_selected(&mut self) {
        let Some(pane) = self.selected_pane() else {
            self.notice = Some("No pane available to watch".to_owned());
            return;
        };

        self.pending_prompt = Some(ConsentPrompt {
            identity: pane.identity.clone(),
            label: pane.label(),
        });
    }

    pub fn request_watch_focused(&mut self) {
        let Some(pane) = self.focused_pane() else {
            self.notice = Some("No focused terminal pane available to watch".to_owned());
            return;
        };

        self.pending_prompt = Some(ConsentPrompt {
            identity: pane.identity.clone(),
            label: pane.label(),
        });
    }

    pub fn confirm_pending(&mut self) {
        let Some(prompt) = self.pending_prompt.take() else {
            return;
        };

        let state = if self.pane_exists(&prompt.identity) {
            WatchState::Watched
        } else {
            WatchState::Stale
        };
        self.set_watch(prompt.identity, state);
        self.notice = Some(match state {
            WatchState::Watched => "Pane is now watched".to_owned(),
            WatchState::Stale => "Pane disappeared before watch confirmation".to_owned(),
            _ => unreachable!(),
        });
    }

    pub fn cancel_pending(&mut self) {
        self.pending_prompt = None;
        self.notice = Some("Watch cancelled".to_owned());
    }

    pub fn request_watch_from_agent(&mut self, request: WatchRequest) -> bool {
        let Some(pane) = self.panes.iter().find(|pane| {
            pane.identity.tab_id == request.tab_id && pane.identity.pane_id == request.pane_id
        }) else {
            self.notice = Some(format!(
                "Requested pane no longer exists: tab {} pane {}",
                request.tab_id, request.pane_id
            ));
            return false;
        };

        self.pending_prompt = Some(ConsentPrompt {
            identity: pane.identity.clone(),
            label: format!("{} ({})", pane.label(), sanitize_label(&request.label)),
        });
        true
    }

    pub fn unwatch_selected(&mut self) {
        let Some(identity) = self.selected_pane().map(|pane| pane.identity.clone()) else {
            return;
        };

        self.set_watch(identity, WatchState::Revoked);
        self.notice = Some("Pane watch revoked".to_owned());
    }

    pub fn watch_focused(&mut self) {
        let Some(identity) = self
            .panes
            .iter()
            .find(|pane| pane.focused)
            .map(|pane| pane.identity.clone())
        else {
            self.notice = Some("No focused terminal pane available to watch".to_owned());
            return;
        };

        self.set_watch(identity, WatchState::Watched);
        self.notice = Some("Focused pane is now watched".to_owned());
    }

    pub fn unwatch_focused(&mut self) {
        let Some(identity) = self.revoke_focused_or_only_watched() else {
            return;
        };

        self.notice = Some(format!(
            "Pane watch revoked for tab {} pane {}",
            identity.tab_id, identity.pane_id
        ));
    }

    pub fn revoke_focused_or_only_watched(&mut self) -> Option<PaneIdentity> {
        if let Some(identity) = self
            .panes
            .iter()
            .find(|pane| pane.focused)
            .map(|pane| pane.identity.clone())
            .filter(|identity| self.watch_state(identity) == WatchState::Watched)
        {
            self.set_watch(identity.clone(), WatchState::Revoked);
            return Some(identity);
        }

        let watched = self
            .watches
            .iter()
            .filter(|watch| watch.state == WatchState::Watched)
            .map(|watch| watch.identity.clone())
            .collect::<Vec<_>>();

        if watched.len() == 1 {
            let identity = watched[0].clone();
            self.set_watch(identity.clone(), WatchState::Revoked);
            return Some(identity);
        }

        self.notice = Some("No unambiguous watched pane available to unwatch".to_owned());
        None
    }

    pub fn watch_state(&self, identity: &PaneIdentity) -> WatchState {
        self.watches
            .iter()
            .find(|watch| watch.identity == *identity)
            .map_or(WatchState::Unwatched, |watch| watch.state)
    }

    pub fn watched_count(&self) -> usize {
        self.watches
            .iter()
            .filter(|watch| watch.state == WatchState::Watched)
            .count()
    }

    pub fn pane_identity_for_terminal_id(&self, pane_id: u32) -> Option<&PaneIdentity> {
        self.panes
            .iter()
            .find(|pane| pane.identity.pane_id == pane_id)
            .map(|pane| &pane.identity)
    }

    fn set_watch(&mut self, identity: PaneIdentity, state: WatchState) {
        if let Some(watch) = self
            .watches
            .iter_mut()
            .find(|watch| watch.identity == identity)
        {
            watch.state = state;
        } else {
            self.watches.push(WatchRecord { identity, state });
        }
    }

    fn pane_exists(&self, identity: &PaneIdentity) -> bool {
        self.panes.iter().any(|pane| pane.identity == *identity)
    }

    fn mark_missing_watches_stale(&mut self) {
        let pane_identities: Vec<PaneIdentity> = self
            .panes
            .iter()
            .map(|pane| pane.identity.clone())
            .collect();
        for watch in &mut self.watches {
            if watch.state == WatchState::Watched
                && !pane_identities
                    .iter()
                    .any(|identity| *identity == watch.identity)
            {
                watch.state = WatchState::Stale;
            }
        }
    }
}

fn sanitize_label(label: &str) -> String {
    let sanitized = label
        .chars()
        .map(|character| {
            if character.is_control() {
                ' '
            } else {
                character
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");

    let mut truncated = sanitized.chars().take(80).collect::<String>();
    if sanitized.chars().count() > 80 {
        truncated.push_str("...");
    }
    truncated
}

#[cfg(test)]
mod tests {
    use super::*;
    use zellij_mcp_shared::PaneKind;

    fn identity(pane_id: u32, fingerprint: &str) -> PaneIdentity {
        PaneIdentity::new("session", 1, pane_id, PaneKind::Terminal, 1, fingerprint)
    }

    fn pane(pane_id: u32, title: &str) -> PaneRow {
        PaneRow {
            identity: identity(pane_id, title),
            title: title.to_owned(),
            command: Some(title.to_owned()),
            cwd: Some("~/project".to_owned()),
            focused: pane_id == 1,
        }
    }

    #[test]
    fn starts_with_zero_watched_panes_even_when_panes_exist() {
        let mut state = ConsentState::default();

        state.replace_panes(vec![pane(1, "build"), pane(2, "logs")]);

        assert_eq!(state.watched_count(), 0);
    }

    #[test]
    fn selecting_pane_a_watches_only_pane_a() {
        let mut state = ConsentState::default();
        let pane_a = pane(1, "build");
        let pane_b = pane(2, "logs");
        state.replace_panes(vec![pane_a.clone(), pane_b.clone()]);

        state.request_watch_selected();
        state.confirm_pending();

        assert_eq!(state.watch_state(&pane_a.identity), WatchState::Watched);
        assert_eq!(state.watch_state(&pane_b.identity), WatchState::Unwatched);
        assert_eq!(state.watched_count(), 1);
    }

    #[test]
    fn cancelling_selection_leaves_watch_state_unchanged() {
        let mut state = ConsentState::default();
        state.replace_panes(vec![pane(1, "build")]);

        state.request_watch_selected();
        state.cancel_pending();

        assert_eq!(state.watched_count(), 0);
        assert!(state.pending_prompt().is_none());
    }

    #[test]
    fn pane_movement_preserves_consent_when_identity_stays_valid() {
        let mut state = ConsentState::default();
        let watched = pane(1, "build");
        state.replace_panes(vec![watched.clone(), pane(2, "logs")]);
        state.request_watch_selected();
        state.confirm_pending();

        let moved = PaneRow {
            title: "renamed build".to_owned(),
            focused: false,
            ..watched.clone()
        };
        state.replace_panes(vec![pane(2, "logs"), moved]);

        assert_eq!(state.watch_state(&watched.identity), WatchState::Watched);
    }

    #[test]
    fn pane_closing_during_selection_becomes_stale_instead_of_watched() {
        let mut state = ConsentState::default();
        let disappearing = pane(1, "build");
        state.replace_panes(vec![disappearing.clone(), pane(2, "logs")]);

        state.request_watch_selected();
        state.replace_panes(vec![pane(2, "logs")]);
        state.confirm_pending();

        assert_eq!(state.watch_state(&disappearing.identity), WatchState::Stale);
        assert_eq!(state.watched_count(), 0);
    }

    #[test]
    fn watch_focused_watches_only_the_focused_pane() {
        let mut state = ConsentState::default();
        let mut pane_a = pane(1, "build");
        pane_a.focused = false;
        let mut pane_b = pane(2, "logs");
        pane_b.focused = true;
        state.replace_panes(vec![pane_a.clone(), pane_b.clone()]);

        state.watch_focused();

        assert_eq!(state.watch_state(&pane_a.identity), WatchState::Unwatched);
        assert_eq!(state.watch_state(&pane_b.identity), WatchState::Watched);
    }

    #[test]
    fn request_watch_focused_requires_later_confirmation() {
        let mut state = ConsentState::default();
        let focused = pane(1, "build");
        state.replace_panes(vec![focused.clone(), pane(2, "logs")]);

        state.request_watch_focused();

        assert_eq!(state.watch_state(&focused.identity), WatchState::Unwatched);
        assert_eq!(
            state.pending_prompt().map(|prompt| &prompt.identity),
            Some(&focused.identity)
        );
    }

    #[test]
    fn request_labels_are_sanitized_for_prompt_display() {
        let mut state = ConsentState::default();
        let requested = pane(2, "logs");
        state.replace_panes(vec![requested.clone()]);

        let accepted = state.request_watch_from_agent(WatchRequest {
            request_id: "request-1".to_owned(),
            tab_id: requested.identity.tab_id,
            pane_id: requested.identity.pane_id,
            label: "evil\n\u{1b}[31mspoof\u{1b}[0m text".to_owned(),
            requested_at_ms: 10,
        });

        let label = &state.pending_prompt().unwrap().label;
        assert!(accepted);
        assert!(!label.contains('\n'));
        assert!(!label.contains('\u{1b}'));
        assert!(label.contains("evil [31mspoof [0m text"));
    }

    #[test]
    fn pane_labels_are_sanitized_for_prompt_display() {
        let mut pane = pane(1, "evil\n\u{1b}[31mtitle");
        pane.command = Some("bash\nspoof".to_owned());
        pane.cwd = Some("/tmp\nsecret".to_owned());

        let label = pane.label();

        assert!(!label.contains('\n'));
        assert!(!label.contains('\u{1b}'));
        assert!(label.contains("evil [31mtitle"));
        assert!(label.contains("bash spoof"));
    }

    #[test]
    fn unwatch_focused_revokes_only_the_focused_pane() {
        let mut state = ConsentState::default();
        let mut pane_a = pane(1, "build");
        pane_a.focused = false;
        let mut pane_b = pane(2, "logs");
        pane_b.focused = true;
        state.replace_panes(vec![pane_a.clone(), pane_b.clone()]);
        state.watch_focused();

        state.unwatch_focused();

        assert_eq!(state.watch_state(&pane_a.identity), WatchState::Unwatched);
        assert_eq!(state.watch_state(&pane_b.identity), WatchState::Revoked);
    }

    #[test]
    fn unwatch_falls_back_to_only_watched_pane_when_focus_is_stale() {
        let mut state = ConsentState::default();
        let mut watched = pane(1, "build");
        watched.focused = false;
        let mut focused_unwatched = pane(2, "logs");
        focused_unwatched.focused = true;
        state.replace_panes(vec![watched.clone(), focused_unwatched.clone()]);
        state.set_watch(watched.identity.clone(), WatchState::Watched);

        let revoked = state.revoke_focused_or_only_watched();

        assert_eq!(revoked, Some(watched.identity.clone()));
        assert_eq!(state.watch_state(&watched.identity), WatchState::Revoked);
        assert_eq!(
            state.watch_state(&focused_unwatched.identity),
            WatchState::Unwatched
        );
    }

    #[test]
    fn unwatch_does_not_guess_when_multiple_panes_are_watched() {
        let mut state = ConsentState::default();
        let mut pane_a = pane(1, "build");
        pane_a.focused = false;
        let mut pane_b = pane(2, "logs");
        pane_b.focused = false;
        let mut focused_unwatched = pane(3, "shell");
        focused_unwatched.focused = true;
        state.replace_panes(vec![pane_a.clone(), pane_b.clone(), focused_unwatched]);
        state.set_watch(pane_a.identity.clone(), WatchState::Watched);
        state.set_watch(pane_b.identity.clone(), WatchState::Watched);

        let revoked = state.revoke_focused_or_only_watched();

        assert!(revoked.is_none());
        assert_eq!(state.watch_state(&pane_a.identity), WatchState::Watched);
        assert_eq!(state.watch_state(&pane_b.identity), WatchState::Watched);
    }

    #[test]
    fn agent_watch_request_targets_existing_pane() {
        let mut state = ConsentState::default();
        let requested = pane(2, "logs");
        state.replace_panes(vec![pane(1, "build"), requested.clone()]);

        let accepted = state.request_watch_from_agent(WatchRequest {
            request_id: "request-1".to_owned(),
            tab_id: requested.identity.tab_id,
            pane_id: requested.identity.pane_id,
            label: "agent request".to_owned(),
            requested_at_ms: 10,
        });

        assert!(accepted);
        assert_eq!(
            state.pending_prompt().map(|prompt| &prompt.identity),
            Some(&requested.identity)
        );
    }

    #[test]
    fn agent_watch_request_rejects_missing_pane_without_prompt() {
        let mut state = ConsentState::default();
        state.replace_panes(vec![pane(1, "build")]);

        let accepted = state.request_watch_from_agent(WatchRequest {
            request_id: "request-1".to_owned(),
            tab_id: 1,
            pane_id: 99,
            label: "agent request".to_owned(),
            requested_at_ms: 10,
        });

        assert!(!accepted);
        assert!(state.pending_prompt().is_none());
        assert!(state
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("Requested pane no longer exists")));
    }

    #[test]
    fn restart_resets_ephemeral_consent() {
        let mut original = ConsentState::default();
        original.replace_panes(vec![pane(1, "build")]);
        original.request_watch_selected();
        original.confirm_pending();

        let mut restarted = ConsentState::default();
        restarted.replace_panes(vec![pane(1, "build")]);

        assert_eq!(original.watched_count(), 1);
        assert_eq!(restarted.watched_count(), 0);
    }
}
