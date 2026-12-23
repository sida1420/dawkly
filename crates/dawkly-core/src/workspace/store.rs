use std::{
    path::{Path, PathBuf},
    sync::Mutex,
};

use rusqlite::Connection;
use serde::Serialize;

use super::{backup, schema, validate_schedule, Result, Workspace};

pub struct Store {
    pub(super) db: Connection,
    pub workspace: Workspace,
    pub(super) directory: Option<PathBuf>,
    recovering: bool,
    pub(super) history_through: Option<i64>,
}

pub type WorkspaceState = Mutex<Store>;

impl Store {
    pub(super) fn open(db: Connection) -> Result<Self> {
        schema::initialize(&db)?;
        let workspace = schema::read(&db)?;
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

    #[cfg(test)]
    pub(super) fn read(db: &Connection) -> Result<Workspace> {
        schema::read(db)
    }

    #[cfg(test)]
    pub(super) fn save(&mut self, workspace: Workspace) -> Result<()> {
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
            schema::write_workspace(
                &tx,
                &workspace,
                self.workspace.schedule != workspace.schedule,
            )?;
            backup::mark_changed(&tx)?;
        }
        schema::set_metadata(&tx, "preferences", &workspace.preferences)?;
        schema::claim(&tx, skipped, now)?;
        tx.commit()?;
        self.workspace = workspace;
        Ok(())
    }

    pub fn metadata<T: serde::de::DeserializeOwned>(&self, key: &str) -> Result<Option<T>> {
        schema::metadata(&self.db, key)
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
            schema::insert_blocks(&tx, &ended, self.workspace.schedule.blocks.len())?;
            backup::mark_changed(&tx)?;
            tx.commit()?;
            self.workspace.schedule.blocks.extend(ended);
        }
        self.history_through = Some(minute);
        Ok(())
    }

    pub fn set_metadata(&self, key: &str, value: &impl Serialize) -> Result<()> {
        schema::set_metadata(&self.db, key, value)
    }

    pub fn claim(&mut self, keys: &[String], time: i64) -> Result<Vec<bool>> {
        let tx = self.db.transaction()?;
        let claimed = schema::claim(&tx, keys, time)?;
        tx.execute(
            "DELETE FROM receipts WHERE handled < ?1",
            [time - 30 * 86400],
        )?;
        tx.commit()?;
        Ok(claimed)
    }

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
            Err(error) if error.is::<schema::NewerDatabaseVersion>() => return Err(error),
            Err(error) => {
                use std::io::Write as _;
                let mut store = Self::open(Connection::open_in_memory()?)?;
                store.recovering = true;
                drop(writeln!(
                    std::io::stderr(),
                    "Dawkly retained an unreadable workspace: {error}"
                ));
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
