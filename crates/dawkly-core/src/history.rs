//! One history for both editors. Scoped undo checks only the most recent entry.
use crate::workspace::{ChoiceSample, Schedule, Workspace};
use std::collections::VecDeque;
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Edit,
    Library,
    Undo,
    Redo,
    Preferences,
    Restore,
}
struct Entry {
    schedule: Schedule,
    library: bool,
    choice: Option<ChoiceSample>,
}
#[derive(Default)]
pub struct History {
    undo: VecDeque<Entry>,
    redo: Vec<Entry>,
}
impl History {
    fn top(&self, change: Change) -> Option<&Entry> {
        match change {
            Change::Undo => self.undo.back(),
            Change::Redo => self.redo.last(),
            _ => None,
        }
    }
    pub fn target(&self, change: Change) -> Option<&Schedule> {
        self.top(change).map(|e| &e.schedule)
    }
    pub fn available(&self, redo: bool, library: bool) -> bool {
        self.top(if redo { Change::Redo } else { Change::Undo })
            .is_some_and(|e| !library || e.library)
    }
    pub fn scrub_sound(&mut self, sound_id: &str) {
        for entry in self.undo.iter_mut().chain(self.redo.iter_mut()) {
            entry.schedule.scrub_sound(sound_id);
        }
    }
    /// A failed write never consumes a history entry or changes suggestion scores.
    pub fn accept(
        &mut self,
        current: &mut Workspace,
        change: Change,
        next: Workspace,
        choice: Option<ChoiceSample>,
    ) -> Option<ChoiceSample> {
        let old = std::mem::replace(current, next).schedule;
        match change {
            Change::Edit | Change::Library => {
                self.redo.clear();
                self.undo.push_back(Entry {
                    schedule: old,
                    library: change == Change::Library,
                    choice: choice.clone(),
                });
                if self.undo.len() > 50 {
                    self.undo.pop_front();
                }
                choice
            }
            Change::Undo | Change::Redo => {
                let mut entry = if change == Change::Undo {
                    self.undo.pop_back()?
                } else {
                    self.redo.pop()?
                };
                entry.schedule = old;
                let choice = entry.choice.clone();
                if change == Change::Undo {
                    self.redo.push(entry)
                } else {
                    self.undo.push_back(entry)
                }
                choice
            }
            Change::Preferences => None,
            Change::Restore => {
                *self = Self::default();
                None
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn history_preserves_preferences_and_stops_at_restore() {
        let mut w = Workspace {
            schedule: Default::default(),
            preferences: json!({"clock":"24"}),
        };
        let mut h = History::default();
        let next:Workspace=serde_json::from_value(json!({"schedule":{"activities":[{"id":"a","name":"Work","color":"#886622"}],"blocks":[]},"preferences":{"clock":"24"}})).unwrap();
        h.accept(&mut w, Change::Edit, next, None);
        let mut changed = w.clone();
        changed.preferences["clock"] = "12".into();
        h.accept(&mut w, Change::Preferences, changed, None);
        let before = h.target(Change::Undo).unwrap().clone();
        assert_eq!(h.target(Change::Undo), Some(&before));
        let undo = Workspace {
            schedule: before,
            preferences: w.preferences.clone(),
        };
        h.accept(&mut w, Change::Undo, undo, None);
        assert_eq!(w.preferences["clock"], "12");
        assert_eq!(h.target(Change::Redo).unwrap().activities.len(), 1);
        let restored = w.clone();
        h.accept(&mut w, Change::Restore, restored, None);
        assert!(h.target(Change::Undo).is_none() && h.target(Change::Redo).is_none());
    }
}
