#[cfg(test)]
mod tests;

use std::{
    collections::HashSet,
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicU64, Ordering},
        Mutex,
    },
    time::Duration,
};

use base64::{engine::general_purpose::STANDARD, Engine};
use chrono::{Local, NaiveDate};
use rusqlite::{params, Connection};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};

use super::{
    claim, set_metadata, validate_schedule, validate_wav, write_workspace, Result, Store,
    UserSound, Workspace, WorkspaceState,
};
use crate::{desktop, reminder::WINDOWS_DEFAULT, scheduler, spike_log::record};
use desktop::backup_dialog::{choose, FileKind};

const FORMAT: &str = "dawkly-backup";
const VERSION: u32 = 1;
const MAX_BYTES: u64 = 256 * 1024 * 1024;
const REVISION: &str = "backup-revision";
const LAST_AUTOMATIC: &str = "last-automatic-backup";
const RETAIN: usize = 7;
static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

#[derive(Serialize, Deserialize)]
struct Archive {
    format: String,
    version: u32,
    workspace: Workspace,
    sounds: Vec<Sound>,
}

#[derive(Serialize, Deserialize)]
struct Sound {
    id: i64,
    name: String,
    #[serde(with = "wav_base64")]
    wav: Vec<u8>,
}

mod wav_base64 {
    use super::*;

    pub fn serialize<S: serde::Serializer>(
        wav: &[u8],
        serializer: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        serializer.serialize_str(&STANDARD.encode(wav))
    }

    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Vec<u8>, D::Error> {
        let encoded = String::deserialize(deserializer)?;
        if encoded.len() > (5_usize * 1024 * 1024).div_ceil(3) * 4 {
            return Err(serde::de::Error::custom(
                "A sound in the backup exceeds 5 MB.",
            ));
        }
        STANDARD.decode(encoded).map_err(serde::de::Error::custom)
    }
}

impl Archive {
    fn snapshot(store: &Store) -> Result<Self> {
        let mut query = store
            .db
            .prepare("SELECT id,name,wav FROM sounds ORDER BY id")?;
        let sounds = query
            .query_map([], |row| {
                Ok(Sound {
                    id: row.get(0)?,
                    name: row.get(1)?,
                    wav: row.get(2)?,
                })
            })?
            .collect::<rusqlite::Result<_>>()?;
        Ok(Self {
            format: FORMAT.into(),
            version: VERSION,
            workspace: store.workspace.clone(),
            sounds,
        })
    }

    fn read(reader: impl Read) -> Result<Self> {
        let mut bytes = Vec::new();
        reader.take(MAX_BYTES + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err("This backup exceeds 256 MB.".into());
        }
        // Inspect the header before decoding version-specific data or its sound payloads.
        #[derive(Deserialize)]
        struct Header {
            format: String,
            version: u32,
        }
        let header: Header =
            serde_json::from_slice(&bytes).map_err(|_| "Choose a valid Dawkly backup file.")?;
        if header.format != FORMAT || header.version != VERSION {
            return Err("This Dawkly backup format version is not supported.".into());
        }
        let mut archive: Self = serde_json::from_slice(&bytes)?;
        archive.workspace.replace_legacy_sounds();
        archive.validate()?;
        Ok(archive)
    }

    fn validate(&self) -> Result<()> {
        validate_schedule(&self.workspace.schedule)?;
        let mut sounds = HashSet::new();
        for item in &self.sounds {
            if item.id <= 0 || item.name.trim().is_empty() || !sounds.insert(item.id) {
                return Err("A sound in the backup has an invalid or duplicate ID.".into());
            }
            validate_wav(&item.wav)?;
        }
        let valid_sound = |sound: &str, inherits| {
            (inherits && sound == "default")
                || matches!(sound, "silent" | WINDOWS_DEFAULT)
                || sound
                    .strip_prefix("custom:")
                    .and_then(|id| id.parse().ok())
                    .is_some_and(|id| sounds.contains(&id))
        };
        let activities = self
            .workspace
            .schedule
            .activities
            .iter()
            .map(|item| (&item.color, item.profile.alerts.as_ref()));
        let blocks = self
            .workspace
            .schedule
            .blocks
            .iter()
            .chain(
                self.workspace
                    .schedule
                    .series
                    .iter()
                    .map(|rule| &rule.template),
            )
            .map(|item| (&item.color, item.alerts()));
        for (color, alerts) in activities.chain(blocks) {
            if !color.strip_prefix('#').is_some_and(|hex| {
                matches!(hex.len(), 3 | 6) && hex.bytes().all(|byte| byte.is_ascii_hexdigit())
            }) {
                return Err("An activity or block in the backup has an invalid color.".into());
            }
            if alerts.is_some_and(|alerts| !valid_sound(&alerts.sound, true)) {
                return Err(
                    "An activity or block refers to a sound missing from the backup.".into(),
                );
            }
        }
        validate_preferences(&self.workspace.preferences, |sound| {
            valid_sound(sound, false)
        })
    }

    fn write(&self, writer: impl Write) -> Result<()> {
        let mut limited = LimitedWriter {
            writer,
            remaining: MAX_BYTES,
        };
        serde_json::to_writer(&mut limited, self)?;
        Ok(())
    }

    fn write_file(&self, path: &Path) -> Result<()> {
        write_file(path, |file| self.write(file))
    }

    fn replace(&self, store: &mut Store, clock: chrono::DateTime<Local>) -> Result<()> {
        let empty = Workspace {
            schedule: Default::default(),
            preferences: serde_json::json!({}),
        };
        let mut restored = self.workspace.clone();
        let minute = scheduler::local_minute(clock);
        restored.schedule.materialize_history(minute);
        let skipped = scheduler::newly_past(&empty, &restored, clock);
        let tx = store.db.transaction()?;
        write_workspace(&tx, &restored, true)?;
        tx.execute_batch("DELETE FROM sounds; DELETE FROM receipts; DELETE FROM metadata WHERE key LIKE 'planning:%';")?;
        for item in &self.sounds {
            tx.execute(
                "INSERT INTO sounds(id,name,wav) VALUES (?1,?2,?3)",
                params![item.id, item.name, item.wav],
            )?;
        }
        let now = clock.timestamp();
        set_metadata(&tx, "workspace-created", &now)?;
        claim(&tx, &skipped, now)?;
        mark_changed(&tx)?;
        tx.commit()?;
        store.workspace = restored;
        store.history_through = Some(minute);
        Ok(())
    }
}

fn write_file(path: &Path, write: impl FnOnce(&mut File) -> Result<()>) -> Result<()> {
    let temporary = path.with_file_name(format!(
        ".dawkly-{}-{}.tmp",
        std::process::id(),
        NEXT_FILE.fetch_add(1, Ordering::Relaxed)
    ));
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    let written = write(&mut file).and_then(|_| Ok(file.sync_all()?));
    drop(file);
    let published = written.and_then(|_| Ok(fs::rename(&temporary, path)?));
    if published.is_err() {
        let _ = fs::remove_file(temporary);
    }
    published
}

struct LimitedWriter<W> {
    writer: W,
    remaining: u64,
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if bytes.len() as u64 > self.remaining {
            return Err(io::Error::other("This backup exceeds 256 MB."));
        }
        let count = self.writer.write(bytes)?;
        self.remaining -= count as u64;
        Ok(count)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

fn validate_preferences(
    data: &serde_json::Value,
    sound_exists: impl Fn(&str) -> bool,
) -> Result<()> {
    let values = data.as_object().ok_or("Invalid backup preferences.")?;
    let contains = |choices: &[&str], value: &serde_json::Value| {
        value.as_str().is_some_and(|text| choices.contains(&text))
    };
    let in_range = |low, high, value: &serde_json::Value| {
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
            "blockTimes" | "notifications" | "wiggle" => value.is_boolean(),
            "descriptionDisplay" => contains(&["none", "block", "menu"], value),
            "planningTime" => value
                .as_str()
                .is_some_and(|time| chrono::NaiveTime::parse_from_str(time, "%H:%M").is_ok()),
            "reminderVolume" => in_range(0, 100, value),
            "advanceMinutes" => in_range(1, 120, value),
            "hiddenBlockActions" => value.as_array().is_some_and(|items| {
                items
                    .iter()
                    .all(|item| contains(&["time", "color", "notifications", "duplicate"], item))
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

pub(super) fn mark_changed(db: &Connection) -> Result<()> {
    db.execute("INSERT INTO metadata VALUES (?1,'1') ON CONFLICT(key) DO UPDATE SET value=CAST(value AS INTEGER)+1", [REVISION])?;
    Ok(())
}

#[derive(Default)]
pub struct Pending(Mutex<Option<Archive>>);

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    file_name: String,
    activities: usize,
    blocks: usize,
    sounds: usize,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Restored {
    workspace: Workspace,
    sounds: Vec<UserSound>,
    recovery_file: Option<String>,
}

async fn run_file_work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work().map_err(|error| error.to_string()))
        .await
        .map_err(|error| error.to_string())?
}

fn check_file(path: &Path, extension: &str) -> Result<()> {
    if !path.is_absolute()
        || !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case(extension))
    {
        return Err(format!("Choose a file with the .{extension} extension.").into());
    }
    Ok(())
}

fn check_range_size(bytes: u64) -> Result<()> {
    if bytes > MAX_BYTES {
        return Err("This range exceeds 256 MB.".into());
    }
    Ok(())
}

#[tauri::command]
pub async fn export_range(
    window: WebviewWindow,
    json: String,
) -> std::result::Result<bool, String> {
    desktop::check_main(&window)?;
    check_range_size(json.len() as u64).map_err(|error| error.to_string())?;
    let Some(path) = choose(&window, FileKind::Range, Some("Dawkly range.json".into())).await?
    else {
        return Ok(false);
    };
    run_file_work(move || {
        check_file(&path, "json")?;
        write_file(&path, |file| Ok(file.write_all(json.as_bytes())?))?;
        Ok(true)
    })
    .await
}

fn read_range(path: &Path) -> Result<String> {
    check_file(path, "json")?;
    let file = File::open(path)?;
    check_range_size(file.metadata()?.len())?;
    let mut json = String::new();
    file.take(MAX_BYTES + 1).read_to_string(&mut json)?;
    check_range_size(json.len() as u64)?;
    Ok(json)
}

#[tauri::command]
pub async fn import_range(window: WebviewWindow) -> std::result::Result<Option<String>, String> {
    desktop::check_main(&window)?;
    let Some(path) = choose(&window, FileKind::Range, None).await? else {
        return Ok(None);
    };
    run_file_work(move || read_range(&path).map(Some)).await
}

#[tauri::command]
pub async fn export_backup(window: WebviewWindow) -> std::result::Result<bool, String> {
    desktop::check_main(&window)?;
    let name = format!("Dawkly-{}.dawkly", Local::now().format("%Y-%m-%d"));
    let Some(file) = choose(&window, FileKind::Backup, Some(name)).await? else {
        return Ok(false);
    };
    let app = window.app_handle().clone();
    run_file_work(move || {
        check_file(&file, "dawkly")?;
        let state = app.state::<WorkspaceState>();
        let archive = {
            let store = state.lock().unwrap();
            if store.is_recovering() {
                return Err("Restore a backup before exporting the timetable.".into());
            }
            Archive::snapshot(&store)?
        };
        archive.write_file(&file)?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn preview_backup(window: WebviewWindow) -> std::result::Result<Option<Preview>, String> {
    desktop::check_main(&window)?;
    *window.state::<Pending>().0.lock().unwrap() = None;
    let Some(path) = choose(&window, FileKind::Backup, None).await? else {
        return Ok(None);
    };
    let app = window.app_handle().clone();
    run_file_work(move || {
        check_file(&path, "dawkly")?;
        let archive = Archive::read(File::open(&path)?)?;
        let preview = Preview {
            file_name: path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned(),
            activities: archive.workspace.schedule.activities.len(),
            blocks: archive.workspace.schedule.blocks.len(),
            sounds: archive.sounds.len(),
        };
        *app.state::<Pending>().0.lock().unwrap() = Some(archive);
        Ok(Some(preview))
    })
    .await
}

#[tauri::command]
pub fn cancel_restore(window: WebviewWindow) -> std::result::Result<(), String> {
    desktop::check_main(&window)?;
    *window.state::<Pending>().0.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
pub async fn restore_backup(window: WebviewWindow) -> std::result::Result<Restored, String> {
    desktop::check_main(&window)?;
    let app = window.app_handle().clone();
    run_file_work(move || {
        let state = app.state::<Pending>();
        let mut pending = state.0.lock().unwrap();
        let archive = pending
            .as_ref()
            .ok_or("Choose a backup to restore first.")?;
        let store_state = app.state::<WorkspaceState>();
        let mut store = store_state.lock().unwrap();
        let recovery_file = restore_into(&mut store, archive)?;
        desktop::tray::popup::refresh_workspace(&app, &store.workspace);
        scheduler::workspace_replaced(&app);
        let restored = Restored {
            workspace: store.workspace.clone(),
            sounds: archive
                .sounds
                .iter()
                .map(|sound| UserSound {
                    id: format!("custom:{}", sound.id),
                    name: sound.name.clone(),
                })
                .collect(),
            recovery_file,
        };
        *pending = None;
        Ok(restored)
    })
    .await
}

fn backup_dir(store: &Store) -> Result<PathBuf> {
    Ok(store.folder()?.join("Backups"))
}

fn restore_into(store: &mut Store, archive: &Archive) -> Result<Option<String>> {
    let clock = Local::now();
    let suffix = format!(
        "{}-{}",
        std::process::id(),
        NEXT_FILE.fetch_add(1, Ordering::Relaxed)
    );
    if store.is_recovering() {
        // A new committed database and an atomic selector leave the damaged original and any SQLite sidecars intact.
        let folder = store.folder()?.to_path_buf();
        let leaf = format!(
            "timetable-recovered-{}-{suffix}.sqlite3",
            clock.timestamp_millis()
        );
        let path = folder.join(&leaf);
        OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)?;
        let result = (|| -> Result<Store> {
            let mut recovered = Store::open(Connection::open(&path)?)?;
            archive.replace(&mut recovered, Local::now())?;
            // Keep Windows Startup Apps as the source of truth after recovering the database.
            recovered.set_metadata("startup-initialized", &true)?;
            write_file(&folder.join("active-workspace"), |file| {
                Ok(file.write_all(leaf.as_bytes())?)
            })?;
            recovered.directory = Some(folder);
            Ok(recovered)
        })();
        match result {
            Ok(recovered) => {
                *store = recovered;
                return Ok(None);
            }
            Err(error) => {
                let _ = fs::remove_file(path);
                return Err(error);
            }
        }
    }
    let file = format!(
        "before-restore-{}-{suffix}.dawkly",
        clock.format("%Y-%m-%d_%H%M%S")
    );
    let directory = backup_dir(store)?.join("Recovery");
    fs::create_dir_all(&directory)?;
    Archive::snapshot(store)?.write_file(&directory.join(&file))?;
    archive.replace(store, Local::now())?;
    Ok(Some(file))
}

#[derive(Serialize, Deserialize)]
struct Automatic {
    day: String,
    revision: u64,
}

fn automatic_backup(state: &WorkspaceState, day: NaiveDate) -> Result<()> {
    let day = day.to_string();
    let (revision, directory, archive) = {
        let store = state.lock().unwrap();
        if store.is_recovering() {
            return Ok(());
        }
        let revision = store.metadata::<u64>(REVISION)?.unwrap_or(0);
        let last = store.metadata::<Automatic>(LAST_AUTOMATIC)?;
        if last.is_some_and(|last| last.day == day || last.revision == revision) {
            return Ok(());
        }
        let archive = Archive::snapshot(&store)?;
        if revision == 0
            && archive.workspace.schedule.activities.is_empty()
            && archive.sounds.is_empty()
            && archive
                .workspace
                .preferences
                .as_object()
                .is_some_and(|prefs| prefs.is_empty())
        {
            return Ok(());
        }
        (revision, backup_dir(&store)?.join("Automatic"), archive)
    };
    fs::create_dir_all(&directory)?;
    archive.write_file(&directory.join(format!("automatic-{day}.dawkly")))?;
    state
        .lock()
        .unwrap()
        .set_metadata(LAST_AUTOMATIC, &Automatic { day, revision })?;
    prune_automatic(&directory)
}

fn prune_automatic(directory: &Path) -> Result<()> {
    let mut files = Vec::new();
    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        let name = entry.file_name();
        let day = name
            .to_str()
            .and_then(|name| name.strip_prefix("automatic-"))
            .and_then(|name| name.strip_suffix(".dawkly"))
            .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok());
        if let Some(day) = day.filter(|_| entry.file_type().is_ok_and(|kind| kind.is_file())) {
            files.push((day, entry.path()));
        }
    }
    files.sort_unstable_by_key(|file| std::cmp::Reverse(file.0));
    for (_, file) in files.into_iter().skip(RETAIN) {
        fs::remove_file(file)?;
    }
    Ok(())
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut check = tokio::time::interval(Duration::from_secs(15 * 60));
        check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            check.tick().await;
            let app = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) =
                    automatic_backup(&app.state::<WorkspaceState>(), Local::now().date_naive())
                {
                    record(&app, format_args!("automatic_backup_failed error={error}"));
                }
            })
            .await;
        }
    });
}
