use chrono::{DateTime, FixedOffset, Local, MappedLocalTime, NaiveDate, NaiveDateTime, TimeZone};
use dawkly_core::{
    scheduler::{finish_plan, local_minute, reconcile, resolve_wall},
    workspace::{Store, Workspace},
    WINDOWS_DEFAULT,
};
use serde_json::json;

fn at(year: i32, month: u32, day: u32, hour: u32, minute: u32) -> DateTime<Local> {
    Local
        .with_ymd_and_hms(year, month, day, hour, minute, 0)
        .single()
        .unwrap_or_else(|| {
            panic!("invalid local datetime {year}-{month:02}-{day:02} {hour:02}:{minute:02}")
        })
}

fn temp_store(name: &str) -> (std::path::PathBuf, Store) {
    let nanos = chrono::Utc::now()
        .timestamp_nanos_opt()
        .unwrap_or_else(|| panic!("timestamp out of nanosecond range"));
    let dir = std::env::temp_dir().join(format!(
        "dawkly-sched-{name}-{}-{nanos}",
        std::process::id(),
    ));
    let store = Store::open_directory(dir.clone())
        .unwrap_or_else(|e| panic!("failed to open temp store {}: {e}", dir.display()));
    (dir, store)
}

#[derive(Clone)]
struct TestEasternTime;

impl TimeZone for TestEasternTime {
    type Offset = FixedOffset;
    fn from_offset(_: &Self::Offset) -> Self {
        Self
    }
    fn offset_from_local_date(&self, date: &NaiveDate) -> MappedLocalTime<Self::Offset> {
        let Some(midnight) = date.and_hms_opt(0, 0, 0) else {
            panic!("invalid midnight for {date}");
        };
        self.offset_from_local_datetime(&midnight)
    }
    fn offset_from_local_datetime(&self, wall: &NaiveDateTime) -> MappedLocalTime<Self::Offset> {
        let matching = |hours| {
            let Some(offset) = FixedOffset::west_opt(hours * 3600) else {
                panic!("invalid west offset hours: {hours}");
            };
            let utc = *wall + chrono::TimeDelta::hours(i64::from(hours));
            (self.offset_from_utc_datetime(&utc) == offset).then_some(offset)
        };
        match (matching(4), matching(5)) {
            (Some(first), Some(second)) => MappedLocalTime::Ambiguous(first, second),
            (Some(offset), None) | (None, Some(offset)) => MappedLocalTime::Single(offset),
            (None, None) => MappedLocalTime::None,
        }
    }
    fn offset_from_utc_date(&self, date: &NaiveDate) -> Self::Offset {
        let Some(midnight) = date.and_hms_opt(0, 0, 0) else {
            panic!("invalid midnight for {date}");
        };
        self.offset_from_utc_datetime(&midnight)
    }
    fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> Self::Offset {
        let Some(spring) = NaiveDate::from_ymd_opt(2026, 3, 8).and_then(|d| d.and_hms_opt(7, 0, 0))
        else {
            panic!("invalid spring transition timestamp");
        };
        let Some(fall) = NaiveDate::from_ymd_opt(2026, 11, 1).and_then(|d| d.and_hms_opt(6, 0, 0))
        else {
            panic!("invalid fall transition timestamp");
        };
        let secs = if (spring..fall).contains(utc) {
            4 * 3600
        } else {
            5 * 3600
        };
        FixedOffset::west_opt(secs).unwrap_or_else(|| panic!("invalid west offset seconds: {secs}"))
    }
}

#[test]
fn reconcile_grace_expiry_claim_failure_batching_and_sound_rules() {
    let now = at(2026, 12, 8, 9, 2);
    let base_start = local_minute(at(2026, 12, 8, 9, 0));
    let (d1, mut store) = temp_store("s1");
    let mut blocks = Vec::new();
    for (i, sound) in ["silent", "custom:1", WINDOWS_DEFAULT, "default"]
        .into_iter()
        .enumerate()
    {
        blocks.push(json!({
            "id": format!("b{i}"), "activityId": "a", "start": base_start, "end": base_start + 30, "color": "#347660",
            "alerts": {"before":"off","start":"both","end":"off","sound": sound}
        }));
    }
    let ws: Workspace = serde_json::from_value(json!({
        "schedule": {"activities":[{"id":"a","name":"Study","color":"#347660"}], "blocks": blocks},
        "preferences": {"reminderVolume": 0, "planningAction": "off"}
    }))
    .unwrap();
    store
        .commit_edit(ws.clone(), now - chrono::TimeDelta::seconds(180))
        .unwrap();

    let rec = reconcile(&mut store, now, false);
    assert!(rec.receipt_error.is_none());
    assert_eq!(rec.deliveries.len(), 1);
    assert_eq!(rec.deliveries[0].count, 4);
    assert!(rec.deliveries[0]
        .popup
        .as_deref()
        .unwrap()
        .ends_with("+1 more"));
    assert!(rec.deliveries[0].toast_sound && rec.deliveries[0].sound.is_none());

    let (d2, mut store2) = temp_store("s2");
    store2
        .commit_edit(ws.clone(), now - chrono::TimeDelta::seconds(180))
        .unwrap();
    assert!(
        reconcile(&mut store2, now + chrono::TimeDelta::seconds(1), false)
            .deliveries
            .is_empty()
    );

    let mut short = ws.clone();
    short.schedule.blocks.truncate(1);
    short.schedule.blocks[0].end = base_start + 1;
    short.schedule.blocks[0]
        .profile
        .alerts
        .as_mut()
        .unwrap()
        .sound = "default".into();
    let (d3, mut store3) = temp_store("s3");
    store3
        .commit_edit(short, now - chrono::TimeDelta::seconds(180))
        .unwrap();
    assert!(reconcile(&mut store3, at(2026, 12, 8, 9, 1), false)
        .deliveries
        .is_empty());

    let (d4, mut store4) = temp_store("s4");
    let mut future_ws = ws;
    future_ws.schedule.blocks.truncate(1);
    future_ws.schedule.blocks[0].start = local_minute(now) + 1;
    future_ws.schedule.blocks[0].end = local_minute(now) + 31;
    store4
        .commit_edit(future_ws, now - chrono::TimeDelta::seconds(180))
        .unwrap();
    let db4 = rusqlite::Connection::open(d4.join("timetable.sqlite3")).unwrap();
    db4.execute_batch("CREATE TRIGGER fail_claim BEFORE INSERT ON receipts BEGIN SELECT RAISE(ABORT,'boom'); END;")
        .unwrap();
    let failed = reconcile(&mut store4, now + chrono::TimeDelta::seconds(60), false);
    assert!(failed.receipt_error.is_some() && failed.deliveries.is_empty());

    let zone = TestEasternTime;
    let spring = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
    let s = resolve_wall(&zone, spring.and_hms_opt(2, 15, 0).unwrap()).unwrap();
    let e = resolve_wall(&zone, spring.and_hms_opt(3, 5, 0).unwrap()).unwrap();
    assert!(e <= s);

    drop((store, store2, store3, store4, db4));
    for d in [d1, d2, d3, d4] {
        drop(std::fs::remove_dir_all(d));
    }
}

#[test]
fn planning_lifecycle_prepare_snooze_finish_and_expiry() {
    let (dir, mut store) = temp_store("plan");
    let trigger = at(2026, 12, 6, 18, 0);
    let check_at = at(2026, 12, 6, 18, 5);
    let check_plan = |store: &mut Store, t, muted| reconcile(store, t, muted).planning.unwrap();

    store
        .set_metadata("workspace-created", &(trigger.timestamp() + 60))
        .unwrap();
    assert!(check_plan(&mut store, check_at, false).0.is_none());

    store
        .set_metadata("workspace-created", &(trigger.timestamp() - 60))
        .unwrap();
    assert!(check_plan(&mut store, check_at, true).0.is_none());
    let (p1, ann1) = check_plan(&mut store, check_at, false);
    let p1 = p1.unwrap();
    assert!(ann1 && p1.open && p1.can_snooze);

    // Second check same week does not re-open; snooze works once (+3600s) then rejects second snooze.
    let (p2, ann2) = check_plan(&mut store, check_at + chrono::TimeDelta::seconds(10), false);
    assert!(!ann2 && !p2.unwrap().open);
    assert!(finish_plan(&store, p1.target + 1, false, check_at).is_err());
    finish_plan(&store, p1.target, true, check_at).unwrap();
    assert!(finish_plan(&store, p1.target, true, check_at).is_err());
    assert!(check_plan(
        &mut store,
        check_at + chrono::TimeDelta::seconds(3599),
        false
    )
    .0
    .is_none());
    let (p3, ann3) = check_plan(
        &mut store,
        check_at + chrono::TimeDelta::seconds(3600),
        false,
    );
    assert!(ann3 && !p3.unwrap().can_snooze);
    finish_plan(
        &store,
        p1.target,
        false,
        check_at + chrono::TimeDelta::seconds(3600),
    )
    .unwrap();
    assert!(check_plan(
        &mut store,
        check_at + chrono::TimeDelta::seconds(3700),
        false
    )
    .0
    .is_none());

    // Expiry once local_day(now) >= target + 7.
    let (dir2, mut store2) = temp_store("plan-exp");
    store2
        .set_metadata("workspace-created", &(trigger.timestamp() - 60))
        .unwrap();
    let (p_exp, _) = check_plan(&mut store2, at(2026, 12, 13, 17, 59), false);
    assert_eq!(p_exp.unwrap().target, p1.target);
    let _ = check_plan(&mut store2, at(2026, 12, 13, 18, 0), false);
    assert!(finish_plan(&store2, p1.target, false, at(2026, 12, 13, 18, 0)).is_err());

    drop((store, store2));
    drop(std::fs::remove_dir_all(dir));
    drop(std::fs::remove_dir_all(dir2));
}
