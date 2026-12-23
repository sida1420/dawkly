//! A frozen v1 database is independent of the current Store schema creator.
use chrono::{Local, TimeZone};
use dawkly_core::{
    scheduler::{self, local_minute},
    workspace::{backup::Archive, Store},
};
use rusqlite::Connection;
use std::path::PathBuf;
struct Scratch(PathBuf);
impl Scratch {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!(
            "dawkly-{name}-{}-{}",
            std::process::id(),
            Local::now().timestamp_micros()
        ));
        if let Err(e) = std::fs::create_dir(&path) {
            panic!("failed to create scratch directory {}: {e}", path.display());
        }
        let db_path = path.join("timetable.sqlite3");
        let db = Connection::open(&db_path)
            .unwrap_or_else(|e| panic!("failed to open {}: {e}", db_path.display()));
        if let Err(e) = db.execute_batch(include_str!(
            "../../../tests/fixtures/schedule/legacy-v1.sql"
        )) {
            panic!("failed to load legacy-v1.sql: {e}");
        }
        Self(path)
    }
    fn open(&self) -> Store {
        let store = Store::open_directory(self.0.clone())
            .unwrap_or_else(|e| panic!("failed to open store {}: {e}", self.0.display()));
        assert!(!store.is_recovering());
        store
    }
    fn db(&self) -> Connection {
        let db_path = self.0.join("timetable.sqlite3");
        Connection::open(&db_path)
            .unwrap_or_else(|e| panic!("failed to open {}: {e}", db_path.display()))
    }
}
impl Drop for Scratch {
    fn drop(&mut self) {
        drop(std::fs::remove_dir_all(&self.0));
    }
}
#[test]
fn legacy_workspace_and_backup_round_trip() {
    let dir = Scratch::new("upgrade");
    let mut store = dir.open();
    let mut data = store.workspace.clone();
    assert_eq!(
        data.schedule.blocks[0].profile.reaction.as_deref(),
        Some("👍")
    );
    data.schedule.blocks[0].profile.note = Some("Đọc sách".into());
    store.commit_edit(data.clone(), Local::now()).unwrap();
    let file = dir.0.join("copy.dawkly");
    Archive::snapshot(&store)
        .unwrap()
        .write_file(&file)
        .unwrap();
    drop(store);
    assert_eq!(
        dir.db()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );
    assert_eq!(dir.open().workspace, data);
    let archived = Archive::read(std::fs::File::open(file).unwrap()).unwrap();
    let other = Scratch::new("restore");
    archived.restore(&mut other.open()).unwrap();
    assert_eq!(other.open().workspace, data);
}
#[test]
fn failed_receipt_insert_rolls_back_data_and_memory() {
    let dir = Scratch::new("rollback");
    let mut store = dir.open();
    let before = store.workspace.clone();
    let mut after = before.clone();
    let now = Local
        .with_ymd_and_hms(2026, 12, 10, 9, 0, 30)
        .single()
        .unwrap();
    let start = local_minute(now);
    after.schedule.blocks[0].start = start;
    after.schedule.blocks[0].end = start + 60;
    after.preferences["clock"] = "12".into();
    assert!(!scheduler::newly_past(&before, &after, now).is_empty());
    let db = dir.db();
    db.execute_batch("CREATE TRIGGER fail_receipt BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT,'test error'); END;").unwrap();
    let err = store.commit_edit(after, now).unwrap_err();
    assert!(err.to_string().contains("test error"));
    assert_eq!(store.workspace, before);
    assert_eq!(dir.open().workspace, before);
    assert_eq!(
        db.query_row("select count(*) from receipts", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        0
    );
}
#[test]
fn scheduler_claim_survives_restart_and_mute() {
    for muted in [false, true] {
        let dir = Scratch::new("receipts");
        let now = Local
            .with_ymd_and_hms(2026, 12, 10, 9, 0, 30)
            .single()
            .unwrap();
        let mut store = dir.open();
        let mut data = store.workspace.clone();
        let start = local_minute(now);
        data.schedule.blocks[0].start = start;
        data.schedule.blocks[0].end = start + 60;
        store
            .commit_edit(data, now - chrono::Duration::minutes(3))
            .unwrap();
        let due = scheduler::reconcile(&mut store, now, muted);
        assert_eq!(due.deliveries.len(), usize::from(!muted));
        if !muted {
            assert!(due.deliveries[0].toast_sound && due.deliveries[0].sound.is_none());
        }
        drop(store);
        assert!(scheduler::reconcile(&mut dir.open(), now, false)
            .deliveries
            .is_empty());
    }
}
#[test]
fn standalone_round_trip() {
    let dir = Scratch::new("standalone");
    let mut store = dir.open();
    let mut data = store.workspace.clone();
    let t = local_minute(Local::now());
    let mut b = dawkly_core::workspace::Block::titled(
        "local".into(),
        "One off".into(),
        "#113344".into(),
        t,
        t + 60,
    );
    b.profile.icon = Some("🌍".into());
    data.schedule.put(b);
    store.commit_edit(data.clone(), Local::now()).unwrap();
    drop(store);
    let store = dir.open();
    assert_eq!(store.workspace, data);
    assert_eq!(
        dir.db()
            .query_row(
                "SELECT COUNT(*) FROM blocks WHERE activity_id IS NULL",
                [],
                |r| r.get::<_, i64>(0)
            )
            .unwrap(),
        1
    );
    let other = Scratch::new("standalone-restore");
    Archive::snapshot(&store)
        .unwrap()
        .restore(&mut other.open())
        .unwrap();
    assert_eq!(other.open().workspace, data);
    let day = t.div_euclid(1440);
    let range = data.schedule.export_range(day, day, true).unwrap();
    let imported = dawkly_core::workspace::Schedule::default()
        .plan_import(&serde_json::to_string(&range).unwrap(), || "test".into())
        .unwrap();
    assert!(imported
        .schedule
        .blocks
        .iter()
        .any(|b| b.standalone() && b.profile.title.as_deref() == Some("One off")));
    assert!(data
        .schedule
        .copy_week(day + 7, |_| true, || "copy".into())
        .blocks
        .iter()
        .any(|b| b.standalone()));
}
