use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PaneKind {
    Terminal,
    Plugin,
}

/// Compound pane identity used to prevent consent from following a reused pane id.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PaneIdentity {
    pub session_id: String,
    pub tab_id: u32,
    pub pane_id: u32,
    pub kind: PaneKind,
    pub generation: u64,
    pub fingerprint: String,
}

impl PaneIdentity {
    pub fn new(
        session_id: impl Into<String>,
        tab_id: u32,
        pane_id: u32,
        kind: PaneKind,
        generation: u64,
        fingerprint: impl Into<String>,
    ) -> Self {
        Self {
            session_id: session_id.into(),
            tab_id,
            pane_id,
            kind,
            generation,
            fingerprint: fingerprint.into(),
        }
    }

    pub fn matches_observed(&self, observed: &ObservedPane) -> bool {
        self.session_id == observed.session_id
            && self.tab_id == observed.tab_id
            && self.pane_id == observed.pane_id
            && self.kind == observed.kind
            && self.generation == observed.generation
            && self.fingerprint == observed.fingerprint
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ObservedPane {
    pub session_id: String,
    pub tab_id: u32,
    pub pane_id: u32,
    pub kind: PaneKind,
    pub generation: u64,
    pub fingerprint: String,
}

impl ObservedPane {
    pub fn from_identity(identity: &PaneIdentity) -> Self {
        Self {
            session_id: identity.session_id.clone(),
            tab_id: identity.tab_id,
            pane_id: identity.pane_id,
            kind: identity.kind,
            generation: identity.generation,
            fingerprint: identity.fingerprint.clone(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pane_identity_mismatch_invalidates_reused_raw_pane_id() {
        let identity = PaneIdentity::new("session-a", 1, 7, PaneKind::Terminal, 42, "cmd:make");
        let mut observed = ObservedPane::from_identity(&identity);

        assert!(identity.matches_observed(&observed));

        observed.fingerprint = "cmd:npm-test".to_owned();

        assert!(!identity.matches_observed(&observed));
    }
}
