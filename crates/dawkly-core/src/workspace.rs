#[cfg(test)]
mod tests {
    use super::*;
    use rusqlite::Connection;
    use serde_json::json;

    #[test]
    fn a_commit_survives_reload_and_invalid_edits_roll_back() {
        let connection = Connection::open_in_memory().unwrap();
        let mut store = Store::open(connection).unwrap();
        let workspace: Workspace = serde_json::from_value(json!({
            "schedule": {
                "activities": [{"id":"a","name":"Study","color":"#ffffff","defaultDuration":45}],
                "blocks": [{"id":"b","activityId":"a","start":24000,"end":24045,"color":"#ffffff"}]
            },
            "preferences":{"theme":"dark"}
        }))
        .unwrap();
        store.save(workspace.clone()).unwrap();
        let mut reopened = Store::open(store.db).unwrap();
        assert_eq!(reopened.workspace, workspace);
        let mut invalid = workspace.clone();
        invalid.schedule.blocks[0].end = invalid.schedule.blocks[0].start;
        assert!(reopened.save(invalid).is_err());
        assert_eq!(Store::open(reopened.db).unwrap().workspace, workspace);
    }

    #[test]
    fn opening_an_old_workspace_replaces_generated_sounds_only() {
        let mut store = Store::open(Connection::open_in_memory().unwrap()).unwrap();
        let workspace: Workspace = serde_json::from_value(json!({
            "schedule": {
                "activities": [{"id":"a","name":"Study","color":"#ffffff",
                    "alerts":{"before":"off","start":"both","end":"off","sound":"windows-default"}}],
                "blocks": [{"id":"b","activityId":"a","start":24000,"end":24045,"color":"#ffffff",
                    "alerts":{"before":"off","start":"sound","end":"off","sound":"windows-default"}}]
            },
            "preferences":{"reminderDefaults":{
                "start":{"mode":"both","sound":"windows-default"},
                "before":{"mode":"sound","sound":"custom:7"},
                "end":{"mode":"sound","sound":"silent"}
            }}
        })).unwrap();
        store.save(workspace.clone()).unwrap();
        store.db.execute_batch("UPDATE activities SET profile = replace(profile, 'windows-default', 'Chime');
            UPDATE blocks SET profile = replace(profile, 'windows-default', 'Soft bell');
            UPDATE metadata SET value = replace(value, 'windows-default', 'Chime') WHERE key = 'preferences';").unwrap();
        let reopened = Store::open(store.db).unwrap();
        assert_eq!(reopened.workspace, workspace);
        assert_eq!(Store::read(&reopened.db).unwrap(), workspace);
    }
}

pub mod backup;
pub mod choices;
pub mod recurrence;
mod schema;
mod sounds;
mod store;
mod validate;

use std::collections::HashSet;

use recurrence::RepeatRule;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use schema::{claim, set_metadata, write_workspace};
pub use sounds::UserSound;
pub use store::{Store, WorkspaceState};
pub(crate) use validate::valid_color;
pub use validate::valid_icon;
use validate::{
    valid_reaction, valid_sound_format, validate_preferences, validate_schedule,
    validate_sound_name, validate_wav,
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertMode {
    #[default]
    Default,
    Popup,
    Sound,
    Both,
    Off,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Alerts {
    pub before: AlertMode,
    pub start: AlertMode,
    pub end: AlertMode,
    pub sound: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct ActivityProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub archived: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub removed_from_library: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alerts: Option<Alerts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default_duration: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_duration: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Activity {
    pub id: String,
    pub name: String,
    pub color: String,
    #[serde(flatten)]
    pub profile: ActivityProfile,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
#[derive(Default)]
pub struct BlockProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reaction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub series_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original_start: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub description_override: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alerts: Option<Alerts>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Block {
    pub id: String,
    pub activity_id: String,
    pub start: i64,
    pub end: i64,
    pub color: String,
    #[serde(flatten)]
    pub profile: BlockProfile,
}

impl Block {
    pub fn standalone(&self) -> bool {
        self.activity_id.is_empty()
    }
    fn valid_title(&self, activities: &HashSet<&String>) -> bool {
        if self.standalone() {
            self.profile
                .title
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty() && s.encode_utf16().count() <= 60)
                && self.profile.icon.as_deref().is_none_or(valid_icon)
        } else {
            activities.contains(&self.activity_id)
                && self.profile.title.is_none()
                && self.profile.icon.is_none()
        }
    }
    pub fn alerts(&self) -> Option<&Alerts> {
        self.profile.alerts.as_ref()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct ChoiceSample {
    pub name: String,
    pub at: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub activities: Vec<Activity>,
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    series: Vec<RepeatRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reaction_choices: Vec<ChoiceSample>,
}

impl Schedule {
    fn map_alert_sounds(&mut self, mut update: impl FnMut(&mut String)) {
        let activity_alerts = self
            .activities
            .iter_mut()
            .filter_map(|activity| activity.profile.alerts.as_mut());
        let block_alerts = self
            .blocks
            .iter_mut()
            .filter_map(|block| block.profile.alerts.as_mut());
        let template_alerts = self
            .series
            .iter_mut()
            .filter_map(|rule| rule.template.profile.alerts.as_mut());
        for alerts in activity_alerts.chain(block_alerts).chain(template_alerts) {
            update(&mut alerts.sound);
        }
    }

    pub(crate) fn scrub_sound(&mut self, sound_id: &str) {
        self.map_alert_sounds(|sound| {
            if sound == sound_id {
                *sound = "default".into();
            }
        });
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Workspace {
    pub schedule: Schedule,
    pub preferences: Value,
}

impl Workspace {
    fn replace_legacy_sounds(&mut self) {
        for event in ["before", "start", "end"] {
            let sound = self
                .preferences
                .get_mut("reminderDefaults")
                .and_then(|defaults| defaults.get_mut(event))
                .and_then(|profile| profile.get_mut("sound"));
            if let Some(sound) = sound {
                if matches!(sound.as_str(), Some("Chime" | "Soft bell")) {
                    *sound = Value::from(crate::WINDOWS_DEFAULT);
                }
            }
        }
        self.schedule.map_alert_sounds(|sound| {
            if matches!(sound.as_str(), "Chime" | "Soft bell") {
                *sound = crate::WINDOWS_DEFAULT.into();
            }
        });
    }
}
