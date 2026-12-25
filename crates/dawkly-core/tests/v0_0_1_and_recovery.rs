use chrono::{Local, TimeZone};
use dawkly_core::{
    workspace::{
        backup::{automatic_backup, Archive},
        Store,
    },
    WINDOWS_DEFAULT,
};
use rusqlite::Connection;
use serde_json::json;
use std::{fs, io::Read, path::PathBuf, sync::Mutex};

struct Scratch(PathBuf);

impl Scratch {
    fn from_sql(name: &str, sql: &str) -> Self {
        let nanos = Local::now()
            .timestamp_nanos_opt()
            .unwrap_or_else(|| panic!("timestamp out of nanosecond range"));
        let path =
            std::env::temp_dir().join(format!("dawkly-{name}-{}-{nanos}", std::process::id(),));
        if let Err(e) = fs::create_dir(&path) {
            panic!("failed to create scratch directory {}: {e}", path.display());
        }
        if !sql.is_empty() {
            let db_path = path.join("timetable.sqlite3");
            let db = Connection::open(&db_path)
                .unwrap_or_else(|e| panic!("failed to open {}: {e}", db_path.display()));
            if let Err(e) = db.execute_batch(sql) {
                panic!("failed to initialize sql fixture: {e}");
            }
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
        drop(fs::remove_dir_all(&self.0));
    }
}

fn wav_with(samples: usize) -> Vec<u8> {
    let data = (samples * 2) as u32;
    let mut w = Vec::with_capacity(44 + data as usize);
    w.extend_from_slice(b"RIFF");
    w.extend_from_slice(&(36 + data).to_le_bytes());
    w.extend_from_slice(
        b"WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data",
    );
    w.extend_from_slice(&data.to_le_bytes());
    w.resize(44 + data as usize, 0);
    w
}

#[test]
fn v0_0_1_database_and_archive_fixtures_round_trip() {
    let dir = Scratch::from_sql(
        "v001",
        include_str!("../../../tests/fixtures/schedule/v0.0.1.sql"),
    );
    assert_eq!(
        dir.db()
            .query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        2
    );
    let store = dir.open();
    assert_eq!(store.workspace.schedule.activities.len(), 1);
    assert_eq!(store.workspace.schedule.blocks.len(), 2);
    assert!(store.workspace.schedule.blocks[1].standalone());
    assert!(!store
        .workspace
        .schedule
        .tray_repeats(40_000 * 1440)
        .is_empty());
    assert_eq!(store.list_sounds().unwrap()[0].id, "custom:1");
    let snap = Archive::snapshot(&store).unwrap();
    let fixture =
        Archive::read(include_str!("../../../tests/fixtures/schedule/v0.0.1.dawkly").as_bytes())
            .unwrap();
    assert_eq!(
        serde_json::to_value(&snap).unwrap(),
        serde_json::to_value(&fixture).unwrap()
    );
    let target = Scratch::from_sql("v001-restore", "");
    fixture.restore(&mut target.open()).unwrap();
    let restored = target.open();
    assert_eq!(restored.workspace, store.workspace);
    assert_eq!(restored.sound(1).unwrap(), store.sound(1).unwrap());
}

#[test]
fn recovering_active_workspace_pointers_and_commit_validation_hold() {
    for bad in [
        "bad.sqlite3",
        "../escape.sqlite3",
        "timetable-recovered-missing.sqlite3",
    ] {
        let dir = Scratch::from_sql("ptr", "");
        fs::write(dir.0.join("active-workspace"), bad).unwrap();
        let mut store = Store::open_directory(dir.0.clone()).unwrap();
        assert!(store.is_recovering(), "{bad}");
        assert!(store
            .commit_edit(store.workspace.clone(), Local::now())
            .is_err());
        assert!(store.import_sound("Tone".into(), vec![]).is_err());
        assert!(store.rename_sound(1, "Tone".into()).is_err());
        assert!(store.delete_sound(1).is_err());
    }
    let dir = Scratch::from_sql(
        "commit-val",
        include_str!("../../../tests/fixtures/schedule/legacy-v1.sql"),
    );
    let mut store = dir.open();
    let before = store.workspace.clone();
    let mut bad_prefs = before.clone();
    bad_prefs.preferences = json!([1, 2]);
    assert!(store.commit_edit(bad_prefs, Local::now()).is_err());
    let mut bad_icon = before.clone();
    bad_icon.schedule.activities[0].profile.icon = Some("ab".into());
    assert!(store.commit_edit(bad_icon, Local::now()).is_err());
    let mut bad_react = before.clone();
    bad_react.schedule.blocks[0].profile.reaction = Some("\x01".into());
    assert!(store.commit_edit(bad_react, Local::now()).is_err());
    let mut bad_name = before.clone();
    bad_name.schedule.activities[0].name = "   ".into();
    assert!(store.commit_edit(bad_name, Local::now()).is_err());
    let mut standalone_repeat = before.clone();
    let mut tpl =
        dawkly_core::workspace::Block::titled("s".into(), "S".into(), "#112233".into(), 60, 120);
    tpl.profile.series_id = None;
    let mut r = serde_json::to_value(&standalone_repeat.schedule).unwrap();
    r["series"] = json!([{
        "id":"r","firstDay":1,"template":tpl,"deletedDays":[],
        "periods":[{"unit":"days","interval":1,"weekdays":[],"anchorDay":0,"fromDay":0,"minute":60,"duration":60}]
    }]);
    standalone_repeat.schedule = serde_json::from_value(r).unwrap();
    assert!(store.commit_edit(standalone_repeat, Local::now()).is_err());
    assert_eq!(store.workspace, before);

    // user_version > 2 propagates newer-version error out of open_directory without entering recovery.
    let newer = Scratch::from_sql("newer-ver", "");
    newer
        .db()
        .execute_batch("PRAGMA user_version = 3;")
        .unwrap();
    let err = Store::open_directory(newer.0.clone())
        .err()
        .expect("user_version 3 should fail");
    assert!(err.to_string().to_lowercase().contains("newer"));
}

#[test]
fn sound_validation_reconcile_ticks_and_receipt_pruning() {
    let dir = Scratch::from_sql("sound-wav", "");
    let mut store = dir.open();
    assert!(store.sound(999).is_err());
    assert!(store
        .import_sound("bad".into(), b"not riff".to_vec())
        .is_err());
    assert!(store
        .import_sound("corrupt".into(), b"RIFF\x24\x00\x00\x00WAVEfmt ".to_vec())
        .is_err());
    assert!(store
        .import_sound("huge".into(), vec![0; 5 * 1024 * 1024 + 1])
        .is_err());
    assert!(store.import_sound("zero".into(), wav_with(0)).is_err());
    assert!(store.import_sound("long".into(), wav_with(80_001)).is_err());
    assert!(store.import_sound("   ".into(), wav_with(800)).is_err());
    assert!(store.import_sound("x".repeat(81), wav_with(800)).is_err());

    // Valid import, rename (valid/blank/missing), delete scrubbing prefs/blocks, Archive round-trip, release_files.
    let id_str = store
        .import_sound("  Chime  ".into(), wav_with(800))
        .unwrap();
    assert_eq!(store.list_sounds().unwrap()[0].name, "Chime");
    assert!(store.rename_sound(1, "   ".into()).is_err());
    assert!(store.rename_sound(99, "Ghost".into()).is_err());
    store.rename_sound(1, "Ding".into()).unwrap();
    assert_eq!(store.list_sounds().unwrap()[0].name, "Ding");
    let mut sws = store.workspace.clone();
    sws.preferences = json!({"reminderDefaults":{"start":{"mode":"sound","sound":id_str}}});
    store.commit_edit(sws, Local::now()).unwrap();
    let snap_bytes = serde_json::to_vec(&Archive::snapshot(&store).unwrap()).unwrap();
    assert_eq!(
        Archive::read(snap_bytes.as_slice())
            .unwrap()
            .preview(std::path::Path::new("snap.dawkly"))
            .sounds,
        1
    );
    let scrubbed = store.delete_sound(1).unwrap();
    assert!(store.list_sounds().unwrap().is_empty());
    assert_eq!(
        scrubbed.preferences["reminderDefaults"]["start"]["sound"],
        WINDOWS_DEFAULT
    );

    // 30-day receipt pruning.
    store.claim(&["old".into()], 100).unwrap();
    store.claim(&["new".into()], 100 + 30 * 86400 + 1).unwrap();
    assert_eq!(
        dir.db()
            .query_row("SELECT COUNT(*) FROM receipts", [], |r| r.get::<_, i64>(0))
            .unwrap(),
        1
    );

    // Reconcile incremental ticks + clock rollback.
    let mut ws = store.workspace.clone();
    ws.schedule = serde_json::from_value(json!({
        "activities":[{"id":"a","name":"Study","color":"#347660"}],
        "blocks":[],
        "series":[{
            "id":"r","firstDay":1,"deletedDays":[],
            "template":{"id":"t","activityId":"a","start":60,"end":120,"color":"#347660"},
            "periods":[{"unit":"days","interval":1,"weekdays":[],"anchorDay":10,"fromDay":10,"minute":60,"duration":60}]
        }]
    }))
    .unwrap();
    store
        .commit_edit(
            ws,
            Local
                .with_ymd_and_hms(1970, 1, 1, 0, 0, 0)
                .single()
                .unwrap(),
        )
        .unwrap();
    store.reconcile_history(10 * 1440 + 120).unwrap();
    assert_eq!(store.workspace.schedule.blocks.len(), 1);
    store.reconcile_history(10 * 1440 + 60).unwrap();
    assert_eq!(store.workspace.schedule.blocks.len(), 1);
    store.reconcile_history(11 * 1440 + 120).unwrap();
    assert_eq!(store.workspace.schedule.blocks.len(), 2);
    store.release_files();
    fs::remove_file(dir.0.join("timetable.sqlite3")).unwrap();
}

#[test]
fn automatic_backup_guards_retention_and_validation_bounds() {
    let dir = Scratch::from_sql("auto-rec", "");
    fs::write(dir.0.join("timetable.sqlite3"), b"bad").unwrap();
    let rec = Store::open_directory(dir.0.clone()).unwrap();
    let day = chrono::NaiveDate::from_ymd_opt(2026, 12, 10).unwrap();
    automatic_backup(&Mutex::new(rec), day).unwrap();
    assert!(!dir.0.join("Backups/Automatic").exists());

    let dir2 = Scratch::from_sql("auto-rev0", "");
    let mut store = Store::open_directory(dir2.0.clone()).unwrap();
    store.import_sound("Bell".into(), wav_with(800)).unwrap();
    dir2.db()
        .execute("DELETE FROM metadata WHERE key = 'backup-revision'", [])
        .unwrap();
    let auto_dir = dir2.0.join("Backups/Automatic");
    fs::create_dir_all(&auto_dir).unwrap();
    fs::write(auto_dir.join("notes.txt"), b"keep").unwrap();
    fs::create_dir_all(auto_dir.join("subdir")).unwrap();
    automatic_backup(&Mutex::new(store), day).unwrap();
    assert!(auto_dir.join("automatic-2026-12-10.dawkly").is_file());
    assert!(auto_dir.join("notes.txt").is_file());
    assert!(auto_dir.join("subdir").is_dir());

    let oversized = std::io::repeat(b' ').take(256 * 1024 * 1024 + 1);
    assert!(Archive::read(oversized).is_err());

    // Exhaustive negative preference validation enforced via both Store::commit_edit and Archive::read.
    let dir3 = Scratch::from_sql("prefs-val", "");
    let mut store3 = dir3.open();
    let now = Local::now();
    for (k, v) in [
        ("startupMode", json!("bad")),
        ("planningAction", json!("bad")),
        ("firstDay", json!(2)),
        ("planningDay", json!(7)),
        ("snap", json!(12)),
        ("activeRange", json!(3.0)),
        ("planningTime", json!("24:00")),
        ("reminderVolume", json!(101)),
        ("advanceMinutes", json!(0)),
        ("hiddenBlockActions", json!(["bogus"])),
        (
            "reminderDefaults",
            json!({"start":{"mode":"bogus","sound":WINDOWS_DEFAULT}}),
        ),
        ("unknownKey", json!(true)),
    ] {
        let mut ws = store3.workspace.clone();
        ws.preferences = json!({k: v});
        assert!(
            store3.commit_edit(ws.clone(), now).is_err(),
            "commit_edit {k}"
        );
        let raw_arch = json!({
            "format": "dawkly-backup",
            "version": 1,
            "schedule": ws.schedule,
            "preferences": {k: v},
            "sounds": []
        })
        .to_string();
        assert!(
            Archive::read(raw_arch.as_bytes()).is_err(),
            "Archive::read {k}"
        );
    }
}
