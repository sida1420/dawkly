use super::{platform, session::id, App, Message, Panel};
use dawkly_core::{
    range::ImportPlan,
    workspace::{
        backup::{self, Archive},
        WorkspaceState,
    },
};
use iced::Task;
use std::{fs::File, io::Read, path::PathBuf, sync::Arc};

#[derive(Clone, Copy)]
pub enum FileAction {
    Backup,
    Restore,
    Export(i64, i64, bool),
    Import,
    Sound,
}
#[derive(Clone)]
pub enum Outcome {
    Done(String),
    Backup(String, Arc<Archive>),
    Import(Arc<ImportPlan>),
    Sound,
    Cancel,
}

fn run_file_action(
    store: &WorkspaceState,
    op: FileAction,
    path: Result<Option<PathBuf>, String>,
) -> Result<Outcome, Box<dyn std::error::Error>> {
    let Some(path) = path? else {
        return Ok(Outcome::Cancel);
    };
    if !matches!(op, FileAction::Restore)
        && store
            .lock()
            .map_err(|_| "Workspace lock poisoned.")?
            .is_recovering()
    {
        return Err("Restore your timetable first.".into());
    }
    match op {
        FileAction::Backup => {
            let guard = store.lock().map_err(|_| "Workspace lock poisoned.")?;
            let data = Archive::snapshot(&guard)?;
            data.write_file(&path)?;
        }
        FileAction::Restore => {
            backup::check_file(&path, "dawkly")?;
            let data = Archive::read(File::open(&path)?)?;
            let info = data.preview(&path);
            return Ok(Outcome::Backup(
                format!(
                    "{} activities · {} blocks · {} sounds",
                    info.activities, info.blocks, info.sounds
                ),
                Arc::new(data),
            ));
        }
        FileAction::Export(a, b, notes) => {
            let range = store
                .lock()
                .map_err(|_| "Workspace lock poisoned.")?
                .workspace
                .schedule
                .export_range(a, b, notes)?;
            range.write(&path)?;
        }
        FileAction::Import => {
            let json = backup::read_range(&path)?;
            let plan = store
                .lock()
                .map_err(|_| "Workspace lock poisoned.")?
                .workspace
                .schedule
                .plan_import(&json, id)?;
            return Ok(Outcome::Import(Arc::new(plan)));
        }
        FileAction::Sound => {
            let mut bytes = vec![];
            File::open(&path)?
                .take(5 * 1024 * 1024 + 1)
                .read_to_end(&mut bytes)?;
            let name = path
                .file_stem()
                .ok_or("Missing sound name")?
                .to_string_lossy()
                .chars()
                .take(80)
                .collect();
            store
                .lock()
                .map_err(|_| "Workspace lock poisoned.")?
                .import_sound(name, bytes)?;
            return Ok(Outcome::Sound);
        }
    }
    Ok(Outcome::Done(format!("Saved {}", path.display())))
}

impl App {
    pub fn pick_file(&mut self, op: FileAction) -> Task<Message> {
        let Some(window) = self.main else {
            return Task::none();
        };
        if !matches!(op, FileAction::Restore)
            && self
                .session
                .store
                .lock()
                .unwrap_or_else(|e| panic!("workspace store lock poisoned: {e}"))
                .is_recovering()
        {
            self.error = Some("Restore your timetable first.".into());
            return Task::none();
        }
        self.session.pending = true;
        let owner = self.handle;
        let store = self.session.store.clone();
        let date = chrono::Local::now().format("%Y-%m-%d").to_string();
        let (label, ext, save) = match op {
            FileAction::Backup => ("Dawkly backup", "dawkly", true),
            FileAction::Restore => ("Dawkly backup", "dawkly", false),
            FileAction::Export(..) => ("Dawkly date range", "json", true),
            FileAction::Import => ("Dawkly date range", "json", false),
            FileAction::Sound => ("Wave audio", "wav", false),
        };
        let name = save.then(|| format!("Dawkly-{date}.{ext}"));
        iced::window::run(window, move |_| {
            platform::dialog::choose(owner, label, ext, name.as_deref())
        })
        .then(move |path| {
            let store = store.clone();
            Task::perform(
                tokio::task::spawn_blocking(move || {
                    run_file_action(&store, op, path).map_err(|e| e.to_string())
                }),
                |r| Message::FileDone(r.unwrap_or_else(|e| Err(e.to_string()))),
            )
        })
    }
    pub fn file_result(&mut self, outcome: Outcome) -> Task<Message> {
        match outcome {
            Outcome::Cancel => Task::none(),
            Outcome::Done(text) => {
                let task = if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.panel == Panel::Export)
                {
                    if self.editor.as_ref().is_some_and(|e| e.from_settings) {
                        self.open_editor(Panel::Settings, None)
                    } else {
                        self.cancel();
                        Task::none()
                    }
                } else {
                    Task::none()
                };
                self.error = Some(text);
                task
            }
            Outcome::Sound => {
                self.reload_sounds();
                self.error = None;
                Task::none()
            }
            Outcome::Backup(summary, backup) => {
                let task = self.open_editor(Panel::Restore, None);
                self.archive = Some((summary, backup));
                task
            }
            Outcome::Import(plan) => {
                let task = self.open_editor(Panel::Import, None);
                let ghosts = plan
                    .schedule
                    .blocks
                    .iter()
                    .skip(self.session.data.schedule.blocks.len())
                    .cloned()
                    .collect();
                self.grid.preview(ghosts, false);
                self.import = Some(plan);
                if let Some(first) = self.grid.ghosts.iter().map(|b| b.start).min() {
                    self.preview_week(crate::session::week_start(first, self.session.first_day()));
                }
                task
            }
        }
    }
    pub fn reload_sounds(&mut self) {
        self.sounds = self
            .session
            .store
            .lock()
            .unwrap_or_else(|e| panic!("workspace store lock poisoned: {e}"))
            .list_sounds()
            .unwrap_or_default();
    }
}
