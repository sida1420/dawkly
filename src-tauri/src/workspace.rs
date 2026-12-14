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
pub(crate) mod backup;
mod recurrence;
use recurrence::RepeatRule;

use std::{
    collections::HashSet,
    path::{Path, PathBuf},
    sync::Mutex,
};

use rusqlite::{params, Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::desktop::check_main;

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
struct ActivityProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    archived: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    removed_from_library: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alerts: Option<Alerts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    default_duration: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    last_duration: Option<u32>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
pub struct Activity {
    pub id: String,
    pub name: String,
    color: String,
    #[serde(flatten)]
    profile: ActivityProfile,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct BlockProfile {
    #[serde(skip_serializing_if = "Option::is_none")]
    note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    reaction: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    series_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_day: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    original_start: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description_override: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    alerts: Option<Alerts>,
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
    profile: BlockProfile,
}

impl Block {
    pub fn alerts(&self) -> Option<&Alerts> {
        self.profile.alerts.as_ref()
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
struct ReactionChoice {
    name: String,
    at: i64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Schedule {
    pub activities: Vec<Activity>,
    pub blocks: Vec<Block>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    series: Vec<RepeatRule>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    reaction_choices: Vec<ReactionChoice>,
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
                    *sound = Value::from(crate::reminder::WINDOWS_DEFAULT);
                }
            }
        }
        let activity_alerts = self
            .schedule
            .activities
            .iter_mut()
            .filter_map(|activity| activity.profile.alerts.as_mut());
        let block_alerts = self
            .schedule
            .blocks
            .iter_mut()
            .filter_map(|block| block.profile.alerts.as_mut());
        let templates = self
            .schedule
            .series
            .iter_mut()
            .filter_map(|rule| rule.template.profile.alerts.as_mut());
        for alerts in activity_alerts.chain(block_alerts).chain(templates) {
            if matches!(alerts.sound.as_str(), "Chime" | "Soft bell") {
                alerts.sound = crate::reminder::WINDOWS_DEFAULT.into();
            }
        }
    }
}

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
        if version > 1 {
            return Err("This timetable was saved by a newer version of Dawkly.".into());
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
                    activity_id: row.get(1)?,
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

    fn folder(&self) -> Result<&Path> {
        self.directory
            .as_deref()
            .ok_or_else(|| "Dawkly’s data folder is unavailable.".into())
    }

    fn open_directory(directory: PathBuf) -> Result<Self> {
        std::fs::create_dir_all(&directory)?;
        let path = Self::active_database(&directory);
        let result = path.and_then(|path| Self::open(Connection::open(path)?));
        let mut store = match result {
            Ok(store) => store,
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
fn valid_reaction(value: &str) -> bool {
    value.len() <= 128
        && !value.chars().any(char::is_control)
        && value
            .chars()
            .any(|ch| matches!(ch as u32, 0xa9 | 0xae | 0x203c..=0x3299 | 0x1f000..=0x1ffff))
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
            .is_some_and(|icon| !["💼", "📚", "🏃", "🏠", "🛒", "🍴", "🎮"].contains(&icon))
        {
            return Err("Invalid activity icon.".into());
        }
        if item.id.is_empty() || item.name.trim().is_empty() || !activities.insert(&item.id) {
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
            || !activities.contains(&item.activity_id)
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
    if !workspace.preferences.is_object() {
        return Err("Invalid timetable preferences.".into());
    }
    if write_schedule {
        validate_schedule(&workspace.schedule)?;
        set_metadata(db, "series", &workspace.schedule.series)?;
        set_metadata(db, "reaction-choices", &workspace.schedule.reaction_choices)?;
        db.execute_batch("DELETE FROM blocks; DELETE FROM activities;")?;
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
            item.activity_id,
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

pub fn initialize(app: &AppHandle, directory: Option<&std::path::Path>) -> Result<()> {
    let directory = match directory {
        Some(path) => path.to_path_buf(),
        None => app.path().app_data_dir()?,
    };
    let store = Store::open_directory(std::path::absolute(directory)?)?;
    if !store.is_recovering() && store.metadata::<i64>("workspace-created")?.is_none() {
        store.set_metadata("workspace-created", &chrono::Utc::now().timestamp())?;
    }
    app.manage(Mutex::new(store));
    Ok(())
}

#[derive(Serialize)]
pub struct LoadedWorkspace {
    #[serde(flatten)]
    workspace: Workspace,
    session: Option<String>,
}

#[tauri::command]
pub fn load_workspace(window: WebviewWindow) -> std::result::Result<LoadedWorkspace, String> {
    check_main(&window)?;
    let state = window.state::<WorkspaceState>();
    let store = state.lock().unwrap();
    if store.is_recovering() {
        return Err("Dawkly could not open the timetable. The original data is preserved. Use Settings → Data → Restore backup to recover it.".into());
    }
    let workspace = store.workspace.clone();
    drop(store);
    Ok(LoadedWorkspace {
        workspace,
        session: crate::desktop::saved_session(window.app_handle()),
    })
}

#[tauri::command]
pub fn open_data_folder(window: WebviewWindow) -> std::result::Result<(), String> {
    check_main(&window)?;
    let state = window.state::<WorkspaceState>();
    let folder = state
        .lock()
        .unwrap()
        .folder()
        .map_err(|error| error.to_string())?
        .to_path_buf();
    crate::desktop::open_folder(&window, &folder)
}

#[tauri::command]
pub async fn save_workspace(
    window: WebviewWindow,
    mut data: Workspace,
) -> std::result::Result<(), String> {
    check_main(&window)?;
    let app = window.app_handle();
    let state = app.state::<WorkspaceState>();
    let mut store = state.lock().unwrap();
    if store.is_recovering() {
        return Err("Restore a backup before saving this timetable.".into());
    }
    let now = chrono::Local::now();
    validate_schedule(&data.schedule).map_err(|error| error.to_string())?;
    let minute = crate::scheduler::local_minute(now);
    data.schedule.materialize_history(minute);
    let skipped = crate::scheduler::newly_past(&store.workspace, &data, now);
    store
        .save_with_receipts(data, &skipped, now.timestamp())
        .map_err(|error| error.to_string())?;
    store.history_through = Some(minute);
    crate::desktop::tray::popup::refresh_workspace(app, &store.workspace);
    drop(store);
    crate::scheduler::wake(app);
    Ok(())
}

#[derive(Serialize)]
pub struct UserSound {
    id: String,
    name: String,
}

#[tauri::command]
pub fn list_sounds(window: WebviewWindow) -> std::result::Result<Vec<UserSound>, String> {
    check_main(&window)?;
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
    list(&window.state::<WorkspaceState>().lock().unwrap().db).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn import_reminder_sound(
    window: WebviewWindow,
    name: String,
    wav: Vec<u8>,
) -> std::result::Result<String, String> {
    check_main(&window)?;
    validate_wav(&wav).map_err(|error| error.to_string())?;
    let state = window.state::<WorkspaceState>();
    let mut store = state.lock().unwrap();
    if store.is_recovering() {
        return Err("Restore a backup before importing sounds.".into());
    }
    let tx = store.db.transaction().map_err(|error| error.to_string())?;
    tx.execute(
        "INSERT INTO sounds(name,wav) VALUES (?1,?2)",
        params![name, wav],
    )
    .map_err(|error| error.to_string())?;
    let id = tx.last_insert_rowid();
    backup::mark_changed(&tx).map_err(|error| error.to_string())?;
    tx.commit().map_err(|error| error.to_string())?;
    Ok(format!("custom:{id}"))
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
