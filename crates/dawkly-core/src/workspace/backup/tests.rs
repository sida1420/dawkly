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
fn first_backup_includes_standalone_blocks_without_revision_metadata() {
    let directory = Scratch::new();
    let mut store = Store::open_directory(directory.0.clone()).unwrap();
    let mut data = store.workspace.clone();
    data.schedule.blocks.push(crate::workspace::Block::titled(
        "b".into(),
        "Lab".into(),
        "#347660".into(),
        12000,
        12045,
    ));
    store.save(data.clone()).unwrap();
    store
        .db
        .execute("DELETE FROM metadata WHERE key=?1", [REVISION])
        .unwrap();
    automatic_backup(
        &Mutex::new(store),
        NaiveDate::from_ymd_opt(2026, 12, 1).unwrap(),
    )
    .unwrap();
    let file = directory
        .0
        .join("Backups/Automatic/automatic-2026-12-01.dawkly");
    assert_eq!(
        Archive::read(File::open(file).unwrap()).unwrap().workspace,
        data
    );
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

fn repeats() -> serde_json::Value {
    json!({
        "format": FORMAT, "version": VERSION, "sounds": [],
        "workspace": {
            "schedule": {
                "activities": [{"id":"a","name":"Study","color":"#428fdf","icon":"📚"}],
                "blocks": [{
                    "id":"source","activityId":"a","start":9000,"end":9060,"color":"#428fdf",
                    "note":"37 🌟","reaction":"😊","seriesId":"r","originalDay":5,"originalStart":8610
                }],
                "reactionChoices":[{"name":"😊","at":1234567890000_i64}],
                "series": [{
                    "id":"r", "firstDay":1, "deletedDays":[7],
                    "template":{"id":"source","activityId":"a","start":8610,"end":8670,"color":"#428fdf","description":"Quiz"},
                    "periods":[{"unit":"weeks","weekdays":[4,2],"interval":2,"anchorDay":5,"fromDay":5,
                        "untilDay":21,"minute":1410,"duration":60}]
                }]
            }, "preferences": {"firstDay":0,"descriptionDisplay":"menu","wiggle":true,"blockIcons":false,"blockNotes":false,"blockReactions":true,"dimPastBlocks":true}
        }
    })
}

#[test]
fn repeat_history_catches_up_once_after_wake_launch_and_archive_restore() {
    let input = repeats();
    let archive = Archive::read(input.to_string().as_bytes()).unwrap();
    let mut store = Store::open(Connection::open_in_memory().unwrap()).unwrap();
    store.save(archive.workspace.clone()).unwrap();
    assert_eq!(
        serde_json::to_value(Store::read(&store.db).unwrap()).unwrap(),
        input["workspace"]
    );
    let last_end = 22 * 1440 + 30;
    store.history_through = Some(8 * 1440);
    store.reconcile_history(last_end - 1).unwrap();
    assert_eq!(store.workspace.schedule.blocks.len(), 2);
    assert_eq!(store.workspace.schedule.blocks[1].id, "repeat:r:19");
    let running = store.workspace.schedule.repeats_in(last_end - 1, last_end);
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].end, last_end);

    let store = Store::open(store.db).unwrap();
    let mut store = Store::open(store.db).unwrap();
    let saved = &store.workspace.schedule.blocks;
    assert_eq!(saved.len(), 3);
    assert_eq!(saved[2].id, "repeat:r:21");
    assert_eq!(saved[2].profile.note, None);
    assert_eq!(saved[2].profile.reaction, None);
    assert_eq!(saved[2].profile.description.as_deref(), Some("Quiz"));
    let expected = store.workspace.clone();
    archive.replace(&mut store, Local::now()).unwrap();
    assert_eq!(store.workspace, expected);
    assert_eq!(Store::read(&store.db).unwrap(), expected);
    let mut bytes = Vec::new();
    Archive::snapshot(&store)
        .unwrap()
        .write(&mut bytes)
        .unwrap();
    assert_eq!(Archive::read(bytes.as_slice()).unwrap().workspace, expected);
}

#[test]
fn automatic_archives_preserve_annotations_and_do_not_expand_future_rules() {
    let directory = Scratch::new();
    let mut store = Store::open_directory(directory.0.clone()).unwrap();
    let mut input = repeats();
    let schedule = &mut input["workspace"]["schedule"];
    schedule["blocks"] = json!([]);
    schedule["series"][0]["deletedDays"] = json!([]);
    schedule["series"][0]["periods"][0] = json!({
        "unit":"days","weekdays":[],"interval":1,"anchorDay":68000,
        "fromDay":68000,"minute":1410,"duration":60
    });
    let archive = Archive::read(input.to_string().as_bytes()).unwrap();
    archive.replace(&mut store, Local::now()).unwrap();
    let day = NaiveDate::from_ymd_opt(2026, 12, 1).unwrap();
    automatic_backup(&Mutex::new(store), day).unwrap();
    let file = directory
        .0
        .join("Backups")
        .join("Automatic")
        .join("automatic-2026-12-01.dawkly");
    let read = Archive::read(File::open(file).unwrap()).unwrap();
    assert_eq!(read.workspace, archive.workspace);
    assert_eq!(read.workspace.schedule.tray_repeats(0).len(), 2);
}

#[test]
fn invalid_repeat_and_annotation_data_is_rejected_before_restore() {
    for (path, invalid) in [
        ("/schedule/activities/0/icon", json!("bad")),
        ("/schedule/blocks/0/reaction", json!("bad")),
        ("/schedule/reactionChoices/0/at", json!(-5)),
        ("/schedule/series/0/deletedDays", json!([5])),
        ("/schedule/series/0/template/activityId", json!("missing")),
        ("/schedule/series/0/periods/0/interval", json!(0)),
        ("/schedule/series/0/periods/0/anchorDay", json!(i64::MIN)),
        ("/schedule/series/0/periods/0/weekdays", json!([])),
        ("/preferences/descriptionDisplay", json!("bad")),
        ("/preferences/wiggle", json!("true")),
        ("/preferences/blockIcons", json!("false")),
        ("/preferences/blockNotes", json!(0)),
        ("/preferences/blockReactions", json!([])),
        ("/preferences/dimPastBlocks", json!(1)),
    ] {
        let mut input = repeats();
        *input["workspace"].pointer_mut(path).unwrap() = invalid;
        assert!(
            Archive::read(input.to_string().as_bytes()).is_err(),
            "{path}"
        );
    }
}

#[test]
fn catchup_retries_without_rewriting_existing_blocks_or_leaving_partial_rows() {
    let archive = Archive::read(repeats().to_string().as_bytes()).unwrap();
    let mut store = Store::open(Connection::open_in_memory().unwrap()).unwrap();
    store.save(archive.workspace.clone()).unwrap();
    store.history_through = None;
    store.db.execute_batch(
        "CREATE TRIGGER keep_rows BEFORE DELETE ON blocks BEGIN SELECT RAISE(ABORT,'unexpected rewrite'); END;
         CREATE TRIGGER interrupt_catchup BEFORE INSERT ON blocks WHEN NEW.id = 'repeat:r:21'
         BEGIN SELECT RAISE(ABORT,'simulated interrupted save'); END;"
    ).unwrap();
    let end = 22 * 1440 + 30;
    assert!(store.reconcile_history(end).is_err());
    assert_eq!(Store::read(&store.db).unwrap(), archive.workspace);
    assert_eq!(store.workspace, archive.workspace);
    store
        .db
        .execute_batch("DROP TRIGGER interrupt_catchup")
        .unwrap();
    store.reconcile_history(end).unwrap();
    store.reconcile_history(end + 1).unwrap();
    assert_eq!(store.workspace.schedule.blocks.len(), 3);
    assert_eq!(Store::read(&store.db).unwrap(), store.workspace);
}

#[test]
fn range_files_use_utf8_and_do_not_accept_backup_extensions() {
    let directory = Scratch::new();
    let path = directory.0.join("range.json");
    let contents = r#"{"note":"🌟"}"#;
    write_file(&path, |file| Ok(file.write_all(contents.as_bytes())?)).unwrap();
    assert_eq!(read_range(&path).unwrap(), contents);
    assert!(check_file(&path, "dawkly").is_err());
    assert!(check_file(&path.with_extension("dawkly"), "json").is_err());
    assert!(check_file(Path::new("relative.json"), "json").is_err());
    assert!(check_range_size(256 * 1024 * 1024).is_ok());
    assert!(check_range_size(256 * 1024 * 1024 + 1).is_err());
    fs::write(&path, [0xff]).unwrap();
    assert!(read_range(&path).is_err());
}

fn test_wav() -> Vec<u8> {
    let mut wav = b"RIFF\x00\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1F\x00\x00\x80\x3E\x00\x00\x02\x00\x10\x00data\x40\x06\x00\x00".to_vec();
    wav.resize(44 + 1600, 0);
    let size = (wav.len() - 8) as u32;
    wav[4..8].copy_from_slice(&size.to_le_bytes());
    wav
}
