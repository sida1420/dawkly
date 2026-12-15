//! The only two browser preferences carried over to the native client.
//! The timed schedule, sounds, and reminder receipts already live in SQLite.
use crate::workspace::{ChoiceSample, Store};
use serde::{Deserialize, Serialize};
use std::{fs::File, path::Path};

const TIMELINE: &str = "dawly.timeline-view.v1";
const CHOICES: &str = "dawly.activity-choices.v1";

#[derive(Serialize, Deserialize, Debug, PartialEq)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Timeline {
    pub zoom: f32,
    pub minute: f64,
    pub active_range: f64,
}
impl Timeline {
    fn valid(&self) -> bool {
        [1., 1.25, 1.5, 2., 2.5, 3.].contains(&self.zoom)
            && (0.0..=1440.).contains(&self.minute)
            && crate::scale::RATIOS.contains(&self.active_range)
    }
}
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn exclusive(directory: &Path) -> Result<File> {
    std::fs::create_dir_all(directory)?;
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(directory.join("iced.lock"))?;
    lock.try_lock()
        .map_err(|_| "This workspace is open in another version of Dawkly.")?;
    Ok(lock)
}
impl Store {
    pub fn timeline(&self) -> Option<Timeline> {
        self.metadata::<Timeline>(TIMELINE)
            .ok()
            .flatten()
            .filter(Timeline::valid)
    }
    pub fn choices(&self) -> Vec<ChoiceSample> {
        let mut choices = self
            .metadata::<Vec<ChoiceSample>>(CHOICES)
            .ok()
            .flatten()
            .unwrap_or_default();
        choices.retain(valid);
        choices.sort_by_key(|s| s.at);
        choices.drain(..choices.len().saturating_sub(384));
        choices
    }
    pub fn sync_view(
        &self,
        view: Option<&Timeline>,
        choices: Option<&[ChoiceSample]>,
        initial: bool,
    ) -> Result<()> {
        if self.is_recovering() {
            return Err("Restore the timetable before saving the view.".into());
        }
        if view.is_some_and(|v| !v.valid())
            || choices.is_some_and(|s| s.len() > 384 || !s.iter().all(valid))
        {
            return Err("Invalid view or selection history.".into());
        }
        if let Some(view) = view {
            let old = self.timeline();
            if old.is_none() || (!initial && old.as_ref() != Some(view)) {
                self.set_metadata(TIMELINE, view)?;
            }
        }
        if let Some(samples) = choices {
            if !initial || self.metadata::<serde_json::Value>(CHOICES)?.is_none() {
                self.set_metadata(CHOICES, &samples)?;
            }
        }
        Ok(())
    }
}
fn valid(s: &ChoiceSample) -> bool {
    !s.name.trim().is_empty() && s.name.encode_utf16().count() <= 256 && s.at >= 0
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn initial_sync_never_overwrites_and_invalid_data_is_rejected() {
        let dir = std::env::temp_dir().join(format!(
            "dawkly-view-{}-{}",
            std::process::id(),
            chrono::Utc::now().timestamp_nanos_opt().unwrap()
        ));
        let lock = exclusive(&dir).unwrap();
        assert!(exclusive(&dir).is_err());
        let store = Store::open_directory(dir.clone()).unwrap();
        let mut v = Timeline {
            zoom: 1.5,
            minute: 660.,
            active_range: 1.25,
        };
        let sample = ChoiceSample {
            name: "study".into(),
            at: 100,
        };
        store.sync_view(Some(&v), Some(&[sample]), true).unwrap();
        v.zoom = 2.;
        store.sync_view(Some(&v), Some(&[]), true).unwrap();
        assert_eq!(store.timeline().unwrap().zoom, 1.5);
        assert_eq!(store.choices().len(), 1);
        store.sync_view(Some(&v), None, false).unwrap();
        v.zoom = 4.;
        assert!(store.sync_view(Some(&v), None, false).is_err());
        assert_eq!(store.timeline().unwrap().zoom, 2.);
        drop((store, lock));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
