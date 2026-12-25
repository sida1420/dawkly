use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;

use super::{backup, schema, validate_sound_name, validate_wav, Result, Store, Workspace};

#[derive(Serialize)]
pub struct UserSound {
    pub id: String,
    pub name: String,
}

impl Store {
    pub fn sound(&self, id: i64) -> Result<Vec<u8>> {
        Ok(self
            .db
            .query_row("SELECT wav FROM sounds WHERE id = ?1", [id], |row| {
                row.get(0)
            })?)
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
        let rows = tx.execute(
            "UPDATE sounds SET name = ?1 WHERE id = ?2",
            params![name, id],
        )?;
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
            schema::write_workspace(&tx, &next, self.workspace.schedule != next.schedule)?;
        }
        backup::mark_changed(&tx)?;
        tx.commit()?;
        self.workspace = next.clone();
        Ok(next)
    }
}
