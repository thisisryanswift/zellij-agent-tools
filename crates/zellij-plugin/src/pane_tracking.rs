use std::collections::HashMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RawPaneKey {
    pub tab_id: u32,
    pub pane_id: u32,
}

#[derive(Default, Debug, Clone)]
pub struct PaneTracker {
    generations: HashMap<RawPaneKey, PaneGeneration>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaneObservation {
    pub generation: u64,
    pub fingerprint: String,
}

#[derive(Debug, Clone)]
struct PaneGeneration {
    generation: u64,
    fingerprint: String,
    present: bool,
}

impl PaneTracker {
    pub fn observe(&mut self, key: RawPaneKey, fingerprint: &str) -> PaneObservation {
        let tracked = self
            .generations
            .entry(key)
            .and_modify(|tracked| {
                if !tracked.present {
                    tracked.generation = tracked.generation.saturating_add(1);
                    tracked.fingerprint = fingerprint.to_owned();
                }
                tracked.present = true;
            })
            .or_insert_with(|| PaneGeneration {
                generation: 0,
                fingerprint: fingerprint.to_owned(),
                present: true,
            });

        PaneObservation {
            generation: tracked.generation,
            fingerprint: tracked.fingerprint.clone(),
        }
    }

    pub fn mark_presence(&mut self, seen_panes: impl Fn(RawPaneKey) -> bool) {
        for (key, generation) in &mut self.generations {
            generation.present = seen_panes(*key);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key() -> RawPaneKey {
        RawPaneKey {
            tab_id: 1,
            pane_id: 7,
        }
    }

    #[test]
    fn mutable_fingerprint_changes_do_not_change_live_pane_identity() {
        let mut tracker = PaneTracker::default();

        let first = tracker.observe(key(), "title-a:bash");
        let second = tracker.observe(key(), "title-b:bash");

        assert_eq!(first.generation, 0);
        assert_eq!(second.generation, 0);
        assert_eq!(second.fingerprint, "title-a:bash");
    }

    #[test]
    fn reappearing_pane_gets_new_identity() {
        let mut tracker = PaneTracker::default();

        let first = tracker.observe(key(), "title-a:bash");
        tracker.mark_presence(|_| false);
        let second = tracker.observe(key(), "title-b:bash");

        assert_eq!(first.generation, 0);
        assert_eq!(second.generation, 1);
        assert_eq!(second.fingerprint, "title-b:bash");
    }
}
