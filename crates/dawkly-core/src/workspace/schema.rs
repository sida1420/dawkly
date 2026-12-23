use rusqlite::{params, Connection, OptionalExtension};
use serde::Serialize;

use super::{
    valid_sound_format, validate_preferences, validate_schedule, Activity, Block, Result,
    Schedule, Workspace,
};

#[derive(Debug)]
pub(super) struct NewerDatabaseVersion;

impl std::fmt::Display for NewerDatabaseVersion {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("This timetable was saved by a newer version of Dawkly.")
    }
}

impl std::error::Error for NewerDatabaseVersion {}

pub(super) fn initialize(db: &Connection) -> Result<()> {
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
    Ok(())
}

pub(super) fn read(db: &Connection) -> Result<Workspace> {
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
    let mut blocks =
        db.prepare("SELECT id,activity_id,start,end,color,profile FROM blocks ORDER BY ordinal")?;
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

pub(super) fn write_workspace(
    db: &Connection,
    workspace: &Workspace,
    write_schedule: bool,
) -> Result<()> {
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

pub(super) fn insert_blocks(db: &Connection, blocks: &[Block], offset: usize) -> Result<()> {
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

pub(super) fn metadata<T: serde::de::DeserializeOwned>(
    db: &Connection,
    key: &str,
) -> Result<Option<T>> {
    Ok(db
        .query_row("SELECT value FROM metadata WHERE key = ?1", [key], |row| {
            json_column(row, 0)
        })
        .optional()?)
}

pub(super) fn set_metadata(db: &Connection, key: &str, value: &impl Serialize) -> Result<()> {
    db.execute(
        "INSERT INTO metadata VALUES (?1,?2) ON CONFLICT(key) DO UPDATE SET value=excluded.value",
        params![key, serde_json::to_string(value)?],
    )?;
    Ok(())
}

pub(super) fn claim(db: &Connection, keys: &[String], time: i64) -> Result<Vec<bool>> {
    let mut statement = db.prepare("INSERT OR IGNORE INTO receipts VALUES (?1,?2)")?;
    keys.iter()
        .map(|key| Ok(statement.execute(params![key, time])? == 1))
        .collect()
}

pub(super) fn json_column<T: serde::de::DeserializeOwned>(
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
