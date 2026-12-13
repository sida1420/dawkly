use super::*;
use rusqlite::Connection;
use serde_json::json;

struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        let directory = std::env::temp_dir().join(format!(
            "dawkly-backup-test-{}-{}",
            std::process::id(),
            NEXT_FILE.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&directory).unwrap();
        Self(directory)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn a_versioned_archive_round_trips_schedule_and_wav() {
    let mut store = Store::open(Connection::open_in_memory().unwrap()).unwrap();
    let workspace = serde_json::from_value(json!({
        "schedule": {
            "activities": [{"id":"a","name":"Study","color":"#ffffff"}],
            "blocks": [{"id":"b","activityId":"a","start":12000,"end":12045,"color":"#ffffff",
                "alerts":{"before":"off","start":"both","end":"off","sound":"custom:4"}}]
        },
        "preferences": {"theme":"dark"}
    }))
    .unwrap();
    store.save(workspace).unwrap();
    let wav = test_wav();
    store
        .db
        .execute("INSERT INTO sounds VALUES (4, 'Test tone', ?1)", [&wav])
        .unwrap();
    let archive = Archive::snapshot(&store).unwrap();
    let mut bytes = Vec::new();
    archive.write(&mut bytes).unwrap();
    let recovered = Archive::read(bytes.as_slice()).unwrap();
    assert_eq!(recovered.workspace, store.workspace);
    assert_eq!(recovered.sounds[0].id, 4);
    assert_eq!(recovered.sounds[0].wav, wav);
}

#[test]
fn invalid_archive_is_rejected_before_replacement() {
    let input = |version, activity_id| {
        json!({
            "format": FORMAT, "version":version, "sounds":[],
            "workspace": { "schedule": {
                "activities": [{"id":"a","name":"Study","color":"#ffffff"}],
                "blocks": [{"id":"b","activityId":activity_id,"start":12000,"end":12045,"color":"#ffffff",
                    "alerts":{"before":"off","start":"both","end":"off","sound":"custom:4"}}]
            }, "preferences": {"theme":"dark"}}
        })
    };
    for (fixture, message) in [
        (input(2, "a"), "version"),
        (input(1, "missing"), "invalid identity"),
        (input(1, "a"), "sound missing"),
    ] {
        let error = Archive::read(fixture.to_string().as_bytes()).err().unwrap();
        assert!(error.to_string().contains(message), "{error}");
    }
    assert!(Archive::read(b"{ this is corrupted".as_slice()).is_err());
}

#[test]
fn replacement_requires_a_recovery_copy_and_drops_old_runtime_data() {
    let directory = Scratch::new();
    let mut store = Store::open_directory(directory.0.clone()).unwrap();
    let before = Workspace {
        schedule: Default::default(),
        preferences: json!({"theme":"dark"}),
    };
    store.save(before.clone()).unwrap();
    store.set_metadata("planning:2026", &true).unwrap();
    store.set_metadata("startup-initialized", &true).unwrap();
    store
        .claim(&["old".into()], Local::now().timestamp())
        .unwrap();
    let backup_folder = directory.0.join("Backups");
    fs::write(&backup_folder, b"cannot create recovery folder here").unwrap();
    let mut archive = Archive::snapshot(&store).unwrap();
    archive.workspace.preferences = json!({"theme":"light"});
    assert!(restore_into(&mut store, &archive).is_err());
    assert_eq!(store.workspace, before);
    fs::remove_file(&backup_folder).unwrap();
    let recovery = restore_into(&mut store, &archive).unwrap().unwrap();
    let saved =
        Archive::read(File::open(backup_folder.join("Recovery").join(recovery)).unwrap()).unwrap();
    assert_eq!(saved.workspace, before);
    assert_eq!(store.workspace, archive.workspace);
    assert_eq!(
        store.metadata::<bool>("startup-initialized").unwrap(),
        Some(true)
    );
    assert_eq!(store.metadata::<bool>("planning:2026").unwrap(), None);
    assert_eq!(
        store
            .db
            .query_row("SELECT count(*) FROM receipts", [], |row| row
                .get::<_, i64>(0))
            .unwrap(),
        0
    );
}

#[test]
fn damaged_database_remains_in_place_on_recovery_and_restart() {
    let directory = Scratch::new();
    let original = directory.0.join("timetable.sqlite3");
    fs::write(&original, b"damaged database contents").unwrap();
    let mut store = Store::open_directory(directory.0.clone()).unwrap();
    assert!(store.is_recovering());
    let mut archive = Archive::snapshot(&store).unwrap();
    archive.workspace.preferences = json!({"theme":"light"});
    assert_eq!(restore_into(&mut store, &archive).unwrap(), None);
    assert!(!store.is_recovering());
    drop(store);
    assert_eq!(fs::read(&original).unwrap(), b"damaged database contents");
    let reopened = Store::open_directory(directory.0.clone()).unwrap();
    assert_eq!(reopened.workspace, archive.workspace);
}

#[test]
fn automatic_backups_follow_daily_changes_and_keep_seven() {
    let directory = Scratch::new();
    let state = Mutex::new(Store::open_directory(directory.0.clone()).unwrap());
    let first = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    let automatic = directory.0.join("Backups").join("Automatic");
    automatic_backup(&state, first).unwrap();
    assert!(!automatic.exists());
    for offset in 0..9 {
        let date = first + chrono::Days::new(offset);
        mark_changed(&state.lock().unwrap().db).unwrap();
        automatic_backup(&state, date).unwrap();
        automatic_backup(&state, date).unwrap();
    }
    automatic_backup(&state, first + chrono::Days::new(9)).unwrap();
    let mut files: Vec<_> = fs::read_dir(automatic)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    files.sort();
    assert_eq!(files.len(), RETAIN);
    assert_eq!(files.first().unwrap(), "automatic-2026-12-03.dawkly");
    assert_eq!(files.last().unwrap(), "automatic-2026-12-09.dawkly");
}

fn test_wav() -> Vec<u8> {
    let mut wav = b"RIFF\x00\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1F\x00\x00\x80\x3E\x00\x00\x02\x00\x10\x00data\x40\x06\x00\x00".to_vec();
    wav.resize(44 + 1600, 0);
    let size = (wav.len() - 8) as u32;
    wav[4..8].copy_from_slice(&size.to_le_bytes());
    wav
}
