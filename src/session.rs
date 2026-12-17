//! Persist a single accepted edit at a time. The worker never reads the UI draft.
use super::Message;
use chrono::Local;
use dawkly_core::{
    calendar::DAY,
    scheduler::{local_day, local_minute},
    workspace::{choices::popularity, ChoiceSample, Store, Workspace, WorkspaceState},
};
use iced::Task;
use std::{
    fs::File,
    path::PathBuf,
    sync::{Arc, Mutex},
};

pub use dawkly_core::calendar::week_start;
pub fn id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    format!(
        "iced-{}-{}-{}",
        Local::now().timestamp_micros(),
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    )
}
pub use dawkly_core::history::Change;
use dawkly_core::history::History;
pub struct Session {
    pub store: Arc<WorkspaceState>,
    pub data: Workspace,
    pub folder: PathBuf,
    _lock: File,
    pub pending: bool,
    pub demo: bool,
    history: History,
    pub scores: std::collections::HashMap<String, f64>,
    pub choice: Option<String>,
    choices: Vec<ChoiceSample>,
}
impl Session {
    pub fn open() -> Result<(Self, Task<Message>), Box<dyn std::error::Error>> {
        let mut args = std::env::args_os().skip(1);
        let mut folder = None;
        let mut demo = false;
        while let Some(arg) = args.next() {
            if arg == "--workspace-dir" {
                folder = Some(PathBuf::from(
                    args.next().ok_or("Missing workspace directory")?,
                ))
            }
            if arg == "--demo" || arg == "--dense" {
                demo = true;
            }
        }
        let root = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or("Missing LOCALAPPDATA")?)
            .join("Dawkly-Iced");
        let folder = if demo {
            std::env::temp_dir().join(id())
        } else {
            folder.unwrap_or(root)
        };
        if let Some(legacy) = std::env::var_os("APPDATA").and_then(|p| {
            PathBuf::from(p)
                .join("com.dawly.timetable")
                .canonicalize()
                .ok()
        }) {
            if folder.canonicalize().is_ok_and(|p| {
                p.to_string_lossy()
                    .eq_ignore_ascii_case(&legacy.to_string_lossy())
            }) {
                return Err("This workspace belongs to an older Dawkly installation. Restore a backup into the current workspace instead.".into());
            }
        }
        std::fs::create_dir_all(&folder)?;
        let Some(activation) = crate::platform::instance::listen(&folder)? else {
            std::process::exit(0)
        };
        Ok((Self::open_at(folder, demo)?, activation))
    }
    pub fn open_at(folder: PathBuf, demo: bool) -> Result<Self, Box<dyn std::error::Error>> {
        let folder = std::path::absolute(folder)?;
        let lock = dawkly_core::view_state::exclusive(&folder)?;
        let mut store = Store::open_directory(folder.clone())?;
        if !store.is_recovering() && store.metadata::<i64>("workspace-created")?.is_none() {
            store.set_metadata("workspace-created", &Local::now().timestamp())?;
        }
        if demo {
            let mut data = store.workspace.clone();
            data.schedule = serde_json::from_str(include_str!("../assets/demo.json"))?;
            let start = week_start(local_minute(Local::now()), 1);
            for block in &mut data.schedule.blocks {
                block.start += start;
                block.end += start;
            }
            data.preferences["notifications"] = false.into();
            store.commit_edit(data, Local::now())?;
        }
        let choices = store.choices();
        let mut data = store.workspace.clone();
        if let Some(timeline) = store.timeline() {
            if data.preferences["activeRange"].is_null() {
                data.preferences["activeRange"] = timeline.active_range.into();
            }
        }
        Ok(Self {
            store: Arc::new(Mutex::new(store)),
            data,
            folder,
            _lock: lock,
            pending: false,
            demo,
            history: History::default(),
            scores: popularity(&choices),
            choice: None,
            choices,
        })
    }
    pub fn load_view(&self) -> Option<(f32, i64)> {
        let store = self.store.lock().ok()?;
        store
            .timeline()
            .map(|v| (v.zoom, v.minute.round() as i64))
            .or_else(|| store.metadata("iced-view").ok().flatten())
    }
    pub fn save_view(&self, (zoom, minute): (f32, i64)) {
        if self.demo {
            return;
        }
        let v = dawkly_core::view_state::Timeline {
            zoom,
            minute: minute as f64,
            active_range: self.data.preferences["activeRange"].as_f64().unwrap_or(1.),
        };
        let _ = self.store.lock().unwrap().sync_view(Some(&v), None);
    }
    pub fn first_day(&self) -> i64 {
        self.data.preferences["firstDay"]
            .as_i64()
            .unwrap_or(1)
            .clamp(0, 1)
    }
    pub fn current_week(&self) -> i64 {
        week_start(local_day(Local::now()) * DAY, self.first_day())
    }
    pub fn available(&self, redo: bool, library: bool) -> bool {
        self.history.available(redo, library)
    }
    pub fn navigate(&mut self, redo: bool) -> Task<Message> {
        let change = if redo { Change::Redo } else { Change::Undo };
        let Some(schedule) = self.history.target(change) else {
            return Task::none();
        };
        self.commit(
            Workspace {
                schedule: schedule.clone(),
                preferences: self.data.preferences.clone(),
            },
            change,
        )
    }
    pub fn commit(&mut self, data: Workspace, change: Change) -> Task<Message> {
        if self.pending {
            return Task::none();
        }
        if self.data == data
            && matches!(change, Change::Edit | Change::Preferences | Change::Library)
        {
            return Task::done(Message::Cancel);
        }
        self.pending = true;
        let store = self.store.clone();
        Task::perform(
            tokio::task::spawn_blocking(move || {
                let mut store = store.lock().unwrap();
                store
                    .commit_edit(data, Local::now())
                    .map_err(|e| e.to_string())?;
                Ok(store.workspace.clone())
            }),
            move |r| {
                Message::Saved(
                    change,
                    r.unwrap_or_else(|e| Err(e.to_string())).map(Arc::new),
                )
            },
        )
    }
    pub fn accept(&mut self, change: Change, data: Workspace) {
        let selected = self.choice.take().map(|name| ChoiceSample {
            name,
            at: Local::now().timestamp_millis(),
        });
        let sample = self.history.accept(&mut self.data, change, data, selected);
        match (change, sample) {
            (Change::Restore, _) => self.choices.clear(),
            (Change::Undo, Some(sample)) => {
                if let Some(i) = self.choices.iter().rposition(|s| *s == sample) {
                    self.choices.remove(i);
                }
            }
            (_, Some(sample)) => {
                self.choices.push(sample);
                self.choices.drain(..self.choices.len().saturating_sub(384));
            }
            _ => return,
        }
        self.scores = popularity(&self.choices);
        let _ = self
            .store
            .lock()
            .unwrap()
            .sync_view(None, Some(&self.choices));
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exclusive_workspace_and_restart() {
        let dir = std::env::temp_dir().join(id());
        let s = Session::open_at(dir.clone(), true).unwrap();
        assert!(Session::open_at(dir.clone(), false).is_err());
        let mut data = s.data.clone();
        data.schedule.blocks[0].profile.note = Some("Việt 🇻🇳".into());
        s.store
            .lock()
            .unwrap()
            .commit_edit(data.clone(), Local::now())
            .unwrap();
        drop(s);
        let reopened = Session::open_at(dir.clone(), false).unwrap();
        assert_eq!(data, reopened.data);
        drop(reopened);
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn monday_and_sunday_boundaries() {
        assert_eq!(week_start(0, 1), -3 * DAY);
        assert_eq!(week_start(0, 0), -4 * DAY);
        assert_eq!(week_start(4 * DAY, 1), 4 * DAY);
    }
}
