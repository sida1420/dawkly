#[cfg(test)]
mod tests {
    use super::*;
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
use recurrence::RepeatRule;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Mutex,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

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

#[derive(Debug)]
struct NewerDatabaseVersion;

impl std::fmt::Display for NewerDatabaseVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("This timetable was saved by a newer version of Dawkly.")
    }
}

impl std::error::Error for NewerDatabaseVersion {}

pub struct Store {
    db: Connection,
    pub workspace: Workspace,
    directory: Option<PathBuf>,
    recovering: bool,
    history_through: Option<i64>,
}

pub type WorkspaceState = Mutex<Store>;

impl Store {
    fn open(db: Connection) -> Result<Self> {
        db.execute_batch("PRAGMA foreign_keys = ON;")?;
        let version = db.pragma_query_value(None, "user_version", |row| row.get::<_, i64>(0))?;
        if version > 2 {
            return Err(NewerDatabaseVersion.into());
        }
        if version == 0 {
            db.execute_batch(
                "BEGIN;
                 CREATE TABLE activities (
                    id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL, name TEXT NOT NULL,
                    color TEXT NOT NULL, profile TEXT NOT NULL
                 );
                 CREATE TABLE blocks (
                    id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL,
                    activity_id TEXT NOT NULL REFERENCES activities(id),
                    start INTEGER NOT NULL, end INTEGER NOT NULL CHECK(end > start),
                    color TEXT NOT NULL, profile TEXT NOT NULL
                 );
                 CREATE TABLE metadata (key TEXT PRIMARY KEY, value TEXT NOT NULL);
                 CREATE TABLE receipts (key TEXT PRIMARY KEY, handled INTEGER NOT NULL);
                 CREATE TABLE sounds (id INTEGER PRIMARY KEY, name TEXT NOT NULL, wav BLOB NOT NULL);
                 PRAGMA user_version = 1;
                 COMMIT;",
            )?;
        }
        let workspace = Self::read(&db)?;
        validate_schedule(&workspace.schedule)?;
        let mut updated = workspace.clone();
        updated.replace_legacy_sounds();
        let mut store = Self {
            db,
            workspace,
            directory: None,
            recovering: false,
            history_through: None,
        };
        if updated != store.workspace {
            store.save_with_receipts(updated, &[], 0)?;
        }
        store.reconcile_history(crate::scheduler::local_minute(chrono::Local::now()))?;
        Ok(store)
    }

    fn read(db: &Connection) -> Result<Workspace> {
        let mut activities =
            db.prepare("SELECT id,name,color,profile FROM activities ORDER BY ordinal")?;
        let activities = activities
            .query_map([], |row| {
                Ok(Activity {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    color: row.get(2)?,
                    profile: json_column(row, 3)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let mut blocks = db.prepare(
            "SELECT id,activity_id,start,end,color,profile FROM blocks ORDER BY ordinal",
        )?;
        let blocks = blocks
            .query_map([], |row| {
                Ok(Block {
                    id: row.get(0)?,
                    activity_id: row.get::<_, Option<String>>(1)?.unwrap_or_default(),
                    start: row.get(2)?,
                    end: row.get(3)?,
                    color: row.get(4)?,
                    profile: json_column(row, 5)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        let preferences = metadata(db, "preferences")?.unwrap_or_else(|| serde_json::json!({}));
        Ok(Workspace {
            schedule: Schedule {
                activities,
                blocks,
                series: metadata(db, "series")?.unwrap_or_default(),
                reaction_choices: metadata(db, "reaction-choices")?.unwrap_or_default(),
            },
            preferences,
        })
    }

    #[cfg(test)]
    fn save(&mut self, workspace: Workspace) -> Result<()> {
        self.save_with_receipts(workspace, &[], 0)
    }

    fn save_with_receipts(
        &mut self,
        mut workspace: Workspace,
        skipped: &[String],
        now: i64,
    ) -> Result<()> {
        workspace.replace_legacy_sounds();
        let changed = self.workspace != workspace;
        let tx = self.db.transaction()?;
        if changed {
            write_workspace(
                &tx,
                &workspace,
                self.workspace.schedule != workspace.schedule,
            )?;
            backup::mark_changed(&tx)?;
        }
        set_metadata(&tx, "preferences", &workspace.preferences)?;
        claim(&tx, skipped, now)?;
        tx.commit()?;
        self.workspace = workspace;
        Ok(())
    }

    pub fn metadata<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        metadata(&self.db, key)
    }

    pub fn reconcile_history(&mut self, minute: i64) -> Result<()> {
        if self.history_through == Some(minute) || self.workspace.schedule.series.is_empty() {
            return Ok(());
        }
        let ended = self
            .workspace
            .schedule
            .elapsed(self.history_through, minute);
        if !ended.is_empty() {
            // Hidden windows need no round trip or rewrite of unrelated timetable rows.
            let tx = self.db.transaction()?;
            insert_blocks(&tx, &ended, self.workspace.schedule.blocks.len())?;
            backup::mark_changed(&tx)?;
            tx.commit()?;
            self.workspace.schedule.blocks.extend(ended);
        }
        self.history_through = Some(minute);
        Ok(())
    }

    pub fn set_metadata(&self, key: &str, value: &impl Serialize) -> Result<()> {
        set_metadata(&self.db, key, value)
    }

    pub fn claim(&mut self, keys: &[String], time: i64) -> Result<Vec<bool>> {
        let tx = self.db.transaction()?;
        let claimed = claim(&tx, keys, time)?;
        tx.execute(
            "DELETE FROM receipts WHERE handled < ?1",
            [time - 30 * 86400],
        )?;
        tx.commit()?;
        Ok(claimed)
    }

    pub fn sound(&self, id: i64) -> Result<Vec<u8>> {
        Ok(self
            .db
            .query_row("SELECT wav FROM sounds WHERE id = ?1", [id], |row| {
                row.get(0)
            })?)
    }

    pub fn is_recovering(&self) -> bool {
        self.recovering
    }

    pub fn folder(&self) -> Result<&Path> {
        self.directory
            .as_deref()
            .ok_or_else(|| "Dawkly’s data folder is unavailable.".into())
    }

    pub fn open_directory(directory: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&directory)?;
        let path = Self::active_database(&directory);
        let result = path.and_then(|path| Self::open(Connection::open(path)?));
        let mut store = match result {
            Ok(store) => store,
            Err(error) if error.is::<NewerDatabaseVersion>() => return Err(error),
            Err(error) => {
                let mut store = Self::open(Connection::open_in_memory()?)?;
                store.recovering = true;
                eprintln!("Dawkly retained an unreadable workspace: {error}");
                store
            }
        };
        store.directory = Some(directory);
        Ok(store)
    }

    pub fn release_files(&mut self) {
        if let Ok(memory) = Connection::open_in_memory() {
            self.db = memory;
        }
    }

    fn active_database(directory: &Path) -> Result<PathBuf> {
        match std::fs::read_to_string(directory.join("active-workspace")) {
            Ok(file) => {
                let file = file.trim();
                let valid = file
                    .strip_prefix("timetable-recovered-")
                    .and_then(|file| file.strip_suffix(".sqlite3"))
                    .is_some_and(|id| {
                        !id.is_empty()
                            && id.bytes().all(|byte| byte.is_ascii_digit() || byte == b'-')
                    });
                if !valid || !directory.join(file).is_file() {
                    return Err("Dawkly’s active database is missing or invalid.".into());
                }
                Ok(directory.join(file))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(directory.join("timetable.sqlite3"))
            }
            Err(error) => Err(error.into()),
        }
    }
}

// Emoji may include skin tones, flags and joined sequences. UI selects one grapheme.
pub fn valid_icon(value: &str) -> bool {
    use unicode_segmentation::UnicodeSegmentation;
    value.graphemes(true).count() == 1 && valid_reaction(value)
}
fn valid_reaction(value: &str) -> bool {
    value.len() <= 128
        && !value.chars().any(char::is_control)
        && value
            .chars()
            .any(|ch| matches!(ch as u32, 0xa9 | 0xae | 0x203c..=0x3299 | 0x1f000..=0x1ffff))
}

pub(crate) fn valid_color(color: &str) -> bool {
    color.strip_prefix('#').is_some_and(|hex| {
        matches!(hex.len(), 3 | 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
    })
}

fn valid_sound_format(sound: &str) -> bool {
    matches!(sound, "silent" | crate::WINDOWS_DEFAULT)
        || sound
            .strip_prefix("custom:")
            .and_then(|id| id.parse::<i64>().ok())
            .is_some_and(|id| id > 0)
}

pub(super) fn validate_preferences(
    data: &Value,
    sound_exists: impl Fn(&str) -> bool,
) -> Result<()> {
    let values = data.as_object().ok_or("Invalid backup preferences.")?;
    let contains = |choices: &[&str], value: &Value| {
        value.as_str().is_some_and(|text| choices.contains(&text))
    };
    let in_range = |low, high, value: &Value| {
        value
            .as_u64()
            .is_some_and(|number| (low..=high).contains(&number))
    };
    for (key, value) in values {
        let valid = match key.as_str() {
            "theme" => contains(&["system", "light", "dark"], value),
            "clock" => contains(&["12", "24"], value),
            "startupMode" => contains(&["smart", "open", "tray"], value),
            "planningAction" => contains(&["open", "notification", "off"], value),
            "firstDay" => in_range(0, 1, value),
            "planningDay" => in_range(0, 6, value),
            "snap" => value
                .as_u64()
                .is_some_and(|value| [5, 10, 15, 30, 60].contains(&value)),
            "activeRange" => value
                .as_f64()
                .is_some_and(|value| [1.0, 1.25, 1.5, 1.75, 2.0].contains(&value)),
            "blockTimes" | "blockIcons" | "blockNotes" | "blockReactions" | "dimPastBlocks"
            | "notifications" | "wiggle" | "deduplicatePlannedTime" | "compactLinks" => {
                value.is_boolean()
            }
            "descriptionDisplay" => contains(&["none", "block", "menu"], value),
            "planningTime" => value
                .as_str()
                .is_some_and(|time| chrono::NaiveTime::parse_from_str(time, "%H:%M").is_ok()),
            "reminderVolume" => in_range(0, 100, value),
            "advanceMinutes" => in_range(1, 120, value),
            "hiddenBlockActions" => value.as_array().is_some_and(|items| {
                items.iter().all(|item| {
                    contains(
                        &[
                            "details",
                            "time",
                            "color",
                            "notifications",
                            "duplicate",
                            "link",
                            "repeat",
                            "transfer",
                            "delete",
                            "reactions",
                        ],
                        item,
                    )
                })
            }),
            "reminderDefaults" => value.as_object().is_some_and(|events| {
                events.iter().all(|(event, profile)| {
                    matches!(event.as_str(), "before" | "start" | "end")
                        && contains(&["popup", "sound", "both", "off"], &profile["mode"])
                        && profile["sound"].as_str().is_some_and(&sound_exists)
                })
            }),
            _ => false,
        };
        if !valid {
            return Err(format!("The backup contains an invalid preference: {key}.").into());
        }
    }
    Ok(())
}

fn validate_schedule(schedule: &Schedule) -> Result<()> {
    if schedule
        .reaction_choices
        .iter()
        .any(|choice| !valid_reaction(&choice.name) || choice.at < 0)
    {
        return Err("Invalid reaction selection history.".into());
    }
    let mut activities = HashSet::new();
    for item in &schedule.activities {
        if item
            .profile
            .icon
            .as_deref()
            .is_some_and(|icon| !valid_icon(icon))
        {
            return Err("Invalid activity icon.".into());
        }
        let name = item.name.trim();
        if item.id.is_empty()
            || name.is_empty()
            || name.encode_utf16().count() > 60
            || !activities.insert(&item.id)
            || !valid_color(&item.color)
            || item
                .profile
                .description
                .as_deref()
                .is_some_and(|d| d.encode_utf16().count() > 500)
            || item
                .profile
                .default_duration
                .is_some_and(|d| !(1..=1440).contains(&d))
        {
            return Err("An activity has a missing or duplicate identity.".into());
        }
    }
    let mut blocks = HashSet::new();
    for item in &schedule.blocks {
        if item
            .profile
            .reaction
            .as_deref()
            .is_some_and(|reaction| !valid_reaction(reaction))
        {
            return Err("Invalid block reaction.".into());
        }
        // Calendar values are local-wall minutes. Bound them before scheduler arithmetic.
        if item.id.is_empty()
            || !blocks.insert(&item.id)
            || !item.valid_title(&activities)
            || !valid_color(&item.color)
            || item
                .profile
                .description
                .as_deref()
                .is_some_and(|d| d.encode_utf16().count() > 500)
            || item.start < recurrence::FIRST_MINUTE
            || item.end <= item.start
            || item.end > recurrence::LAST_MINUTE
        {
            return Err("A block has an invalid identity, activity, or time range.".into());
        }
    }
    schedule.validate_repeats(&activities)
}

fn write_workspace(db: &Connection, workspace: &Workspace, write_schedule: bool) -> Result<()> {
    validate_preferences(&workspace.preferences, valid_sound_format)?;
    if write_schedule {
        validate_schedule(&workspace.schedule)?;
        set_metadata(db, "series", &workspace.schedule.series)?;
        set_metadata(db, "reaction-choices", &workspace.schedule.reaction_choices)?;
        db.execute_batch("DELETE FROM blocks; DELETE FROM activities;")?;
        // Upgrade only on the first standalone write. The surrounding save
        // transaction replaces all rows and rolls back schema and data together.
        if (workspace.schedule.blocks.iter().any(Block::standalone)
            || workspace
                .schedule
                .series
                .iter()
                .any(|s| s.template.standalone()))
            && db.pragma_query_value(None, "user_version", |r| r.get::<_, i64>(0))? == 1
        {
            db.execute_batch(
                "DROP TABLE blocks;
                CREATE TABLE blocks (
                    id TEXT PRIMARY KEY, ordinal INTEGER NOT NULL,
                    activity_id TEXT REFERENCES activities(id),
                    start INTEGER NOT NULL, end INTEGER NOT NULL CHECK(end > start),
                    color TEXT NOT NULL, profile TEXT NOT NULL
                );
                PRAGMA user_version = 2;",
            )?;
        }
        let mut activity = db.prepare("INSERT INTO activities VALUES (?1,?2,?3,?4,?5)")?;
        for (ordinal, item) in workspace.schedule.activities.iter().enumerate() {
            activity.execute(params![
                item.id,
                ordinal as i64,
                item.name,
                item.color,
                serde_json::to_string(&item.profile)?
            ])?;
        }
        insert_blocks(db, &workspace.schedule.blocks, 0)?;
    }
    set_metadata(db, "preferences", &workspace.preferences)
}

fn insert_blocks(db: &Connection, blocks: &[Block], offset: usize) -> Result<()> {
    let mut statement = db.prepare("INSERT INTO blocks VALUES (?1,?2,?3,?4,?5,?6,?7)")?;
    for (ordinal, item) in blocks.iter().enumerate() {
        statement.execute(params![
            item.id,
            (offset + ordinal) as i64,
            (!item.standalone()).then_some(&item.activity_id),
            item.start,
            item.end,
            item.color,
            serde_json::to_string(&item.profile)?
        ])?;
    }
    Ok(())
}

fn metadata<T: serde::de::DeserializeOwned>(db: &Connection, key: &str) -> Result<Option<T>> {
    Ok(db
        .query_row("SELECT value FROM metadata WHERE key = ?1", [key], |row| {
            json_column(row, 0)
        })
        .optional()?)
}

fn set_metadata(db: &Connection, key: &str, value: &impl Serialize) -> Result<()> {
    db.execute(
        "INSERT INTO metadata VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, serde_json::to_string(value)?],
    )?;
    Ok(())
}

fn claim(db: &Connection, keys: &[String], time: i64) -> Result<Vec<bool>> {
    let mut statement = db.prepare("INSERT OR IGNORE INTO receipts VALUES (?1,?2)")?;
    keys.iter()
        .map(|key| Ok(statement.execute(params![key, time])? == 1))
        .collect()
}

fn json_column<T: serde::de::DeserializeOwned>(
    row: &rusqlite::Row<'_>,
    column: usize,
) -> rusqlite::Result<T> {
    serde_json::from_str(&row.get::<_, String>(column)?).map_err(|error| {
        rusqlite::Error::FromSqlConversionFailure(
            column,
            rusqlite::types::Type::Text,
            Box::new(error),
        )
    })
}

#[derive(Serialize)]
pub struct UserSound {
    pub id: String,
    pub name: String,
}

impl Store {
    pub fn commit_edit(
        &mut self,
        mut data: Workspace,
        now: chrono::DateTime<chrono::Local>,
    ) -> Result<()> {
        if self.is_recovering() {
            return Err("Restore a backup before saving this timetable.".into());
        }

        validate_schedule(&data.schedule)?;
        let minute = crate::scheduler::local_minute(now);
        data.schedule.materialize_history(minute);
        let skipped = crate::scheduler::newly_past(&self.workspace, &data, now);
        self.save_with_receipts(data, &skipped, now.timestamp())?;
        self.history_through = Some(minute);

        Ok(())
    }
    pub fn list_sounds(&self) -> Result<Vec<UserSound>> {
        fn list(db: &Connection) -> Result<Vec<UserSound>> {
            let mut query = db.prepare("SELECT id,name FROM sounds ORDER BY id")?;
            let sounds = query.query_map([], |row| {
                Ok(UserSound {
                    id: format!("custom:{}", row.get::<_, i64>(0)?),
                    name: row.get(1)?,
                })
            })?;
            Ok(sounds.collect::<rusqlite::Result<_>>()?)
        }

        list(&self.db)
    }
    pub fn import_sound(&mut self, name: String, wav: Vec<u8>) -> Result<String> {
        if self.is_recovering() {
            return Err("Restore a backup before importing sounds.".into());
        }
        let name = validate_sound_name(name)?;
        validate_wav(&wav)?;
        let tx = self.db.transaction()?;
        tx.execute(
            "INSERT INTO sounds(name,wav) VALUES (?1,?2)",
            params![name, wav],
        )?;
        let id = tx.last_insert_rowid();
        backup::mark_changed(&tx)?;
        tx.commit()?;
        Ok(format!("custom:{id}"))
    }
    pub fn rename_sound(&mut self, id: i64, name: String) -> Result<()> {
        if self.is_recovering() {
            return Err("Restore a backup before renaming sounds.".into());
        }
        let name = validate_sound_name(name)?;
        let tx = self.db.transaction()?;
        let rows = tx.execute("UPDATE sounds SET name = ?1 WHERE id = ?2", params![name, id])?;
        if rows == 0 {
            return Err("That custom sound no longer exists.".into());
        }
        backup::mark_changed(&tx)?;
        tx.commit()?;
        Ok(())
    }
    pub fn delete_sound(&mut self, id: i64) -> Result<Workspace> {
        if self.is_recovering() {
            return Err("Restore a backup before deleting sounds.".into());
        }
        let sound_id = format!("custom:{id}");
        let mut next = self.workspace.clone();
        if let Some(events) = next
            .preferences
            .get_mut("reminderDefaults")
            .and_then(Value::as_object_mut)
        {
            for profile in events.values_mut() {
                if let Some(sound) = profile.get_mut("sound") {
                    if sound.as_str() == Some(&sound_id) {
                        *sound = Value::from(crate::WINDOWS_DEFAULT);
                    }
                }
            }
        }
        next.schedule.scrub_sound(&sound_id);
        let tx = self.db.transaction()?;
        let rows = tx.execute("DELETE FROM sounds WHERE id = ?1", [id])?;
        if rows == 0 {
            return Err("That custom sound no longer exists.".into());
        }
        if next != self.workspace {
            write_workspace(&tx, &next, self.workspace.schedule != next.schedule)?;
        }
        backup::mark_changed(&tx)?;
        tx.commit()?;
        self.workspace = next.clone();
        Ok(next)
    }
}
fn validate_sound_name(name: String) -> Result<String> {
    let trimmed = name.trim().to_owned();
    if trimmed.is_empty() {
        return Err("Enter a sound name.".into());
    }
    if trimmed.encode_utf16().count() > 80 {
        return Err("Use up to 80 characters for the sound name.".into());
    }
    Ok(trimmed)
}
fn validate_wav(wav: &[u8]) -> Result<()> {
    use rodio::Source;
    if wav.len() > 5 * 1024 * 1024 || !wav.starts_with(b"RIFF") || wav.get(8..12) != Some(b"WAVE") {
        return Err("Choose a WAV sound under 5 MB.".into());
    }
    let decoder = rodio::Decoder::try_from(std::io::Cursor::new(wav.to_vec()))
        .map_err(|_| "Choose a valid WAV sound.")?;
    if decoder
        .total_duration()
        .is_none_or(|duration| duration.is_zero() || duration.as_secs_f64() > 10.0)
    {
        return Err("Choose a sound that is 10 seconds or shorter.".into());
    }
    Ok(())
}
