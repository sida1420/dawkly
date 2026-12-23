use chrono::{Local, TimeZone};
use dawkly_core::{
    calendar::{clock_minutes, planned_time_with_options, week_start, DAY},
    history::{Change, History},
    scale::DayScale,
    workspace::{
        recurrence::{RepeatSettings, Unit},
        Activity, Block, Schedule, Store, Workspace,
    },
};
use serde_json::json;

#[test]
fn clock_minutes_week_start_and_planned_time_boundaries() {
    for (input, expected) in [
        ("00:00", Some(0)),
        ("24:00", Some(DAY)),
        ("12:00 am", Some(0)),
        ("12:00 pm", Some(720)),
        ("1:05 PM", Some(785)),
        ("0:00 am", None),
        ("13:00 pm", None),
        ("24:01", None),
        ("9:3", None),
    ] {
        assert_eq!(clock_minutes(input), expected, "{input}");
    }
    for day in [-10, -1, 0, 11016, 19782, 47540] {
        for first in [0, 1] {
            let ws = week_start(day * DAY + 540, first);
            assert!(ws <= day * DAY && day * DAY < ws + 7 * DAY);
            assert_eq!((ws.div_euclid(DAY) + 4 - first).rem_euclid(7), 0);
        }
    }
    let blocks = [
        Block::titled("s1".into(), "One".into(), "#111111".into(), -60, 120),
        Block::titled("s2".into(), "Two".into(), "#222222".into(), 60, 180),
        Block::titled(
            "s3".into(),
            "Out".into(),
            "#333333".into(),
            7 * DAY - 30,
            7 * DAY + 30,
        ),
    ];
    let (gross, g_total) = planned_time_with_options(&blocks, 0, false);
    let (net, n_total) = planned_time_with_options(&blocks, 0, true);
    assert_eq!((gross["s1"], gross["s3"], g_total), (120, 30, 270));
    assert_eq!((net["s1"], n_total), (120, 210));
}

#[test]
fn history_evicts_past_50_and_clears_redo_on_new_edit() {
    let mut w = Workspace {
        schedule: Default::default(),
        preferences: json!({}),
    };
    let mut h = History::default();
    for i in 0..55 {
        let mut next = w.clone();
        next.schedule.put(Block::titled(
            format!("b{i}"),
            "T".into(),
            "#123456".into(),
            60,
            120,
        ));
        h.accept(&mut w, Change::Edit, next, None);
    }
    let mut steps = 0;
    while let Some(target) = h.target(Change::Undo).cloned() {
        let undo = Workspace {
            schedule: target,
            preferences: w.preferences.clone(),
        };
        h.accept(&mut w, Change::Undo, undo, None);
        steps += 1;
    }
    assert_eq!(steps, 50);
    assert!(h.target(Change::Redo).is_some());
    let mut after = w.clone();
    after.schedule.activities.push(Activity {
        id: "x".into(),
        name: "X".into(),
        color: "#123456".into(),
        profile: Default::default(),
    });
    h.accept(&mut w, Change::Library, after, None);
    assert!(h.target(Change::Redo).is_none());
}

#[test]
fn range_import_validation_and_analyze_edge_cases() {
    let mut s = Schedule::default();
    let mut removed = Activity {
        id: "old".into(),
        name: "Study".into(),
        color: "#369".into(),
        profile: Default::default(),
    };
    removed.profile.removed_from_library = Some(true);
    let mut active = Activity {
        id: "act".into(),
        name: "Work".into(),
        color: "#369".into(),
        profile: Default::default(),
    };
    active.profile.description = Some("Default desc".into());
    s.activities.extend([removed, active.clone()]);
    let payload = json!({
        "format":"Dawkly range","version":1,"from":"2026-12-08","through":"2026-12-08",
        "blocks":[
            {"activity":"Study","color":"#369","description":"D","start":"2026-12-08T09:00","end":"2026-12-08T10:00"},
            {"activity":"Work","color":"#abc","description":"Custom","start":"2026-12-08T11:00","end":"2026-12-08T12:00"}
        ]
    });
    let mut seq = 0;
    let plan = s
        .plan_import(&payload.to_string(), || {
            seq += 1;
            format!("n{seq}")
        })
        .unwrap();
    assert_eq!(plan.schedule.activities.len(), 3);
    let work = plan
        .schedule
        .blocks
        .iter()
        .find(|b| b.activity_id == "act")
        .unwrap();
    assert_eq!(work.profile.description_override, Some(true));
    assert_eq!(work.profile.description.as_deref(), Some("Custom"));

    for bad in [
        json!({"format":"Dawkly range","version":1,"from":"2026-12-08","through":"2026-12-08","blocks":[{"activity":"X","color":"#369","description":"","start":"2026-12-09T09:00","end":"2026-12-09T10:00"}]}),
        json!({"format":"Dawkly range","version":1,"from":"2026-12-08","through":"2026-12-08","blocks":[{"activity":"X","color":"#369","icon":"📚","description":"","start":"2026-12-08T09:00","end":"2026-12-08T10:00"}]}),
        json!({"format":"Dawkly range","version":1,"from":"2026-12-08","through":"2026-12-08","blocks":[{"activity":"X","color":"#12","description":"","start":"2026-12-08T09:00","end":"2026-12-08T10:00"}]}),
        json!({"format":"Dawkly range","version":1,"from":"2026-12-08","through":"2026-12-08","blocks":[{"activity":"X","color":"#gggggg","description":"","start":"2026-12-08T09:00","end":"2026-12-08T10:00"}]}),
        json!({"format":"Dawkly range","version":1,"from":"2026-12-08","through":"2026-12-08","blocks":[{"activity":"X","color":"#369","description":"a".repeat(501),"start":"2026-12-08T09:00","end":"2026-12-08T10:00"}]}),
    ] {
        assert!(s.plan_import(&bad.to_string(), || "x".into()).is_err());
    }

    let mut rs = Schedule::default();
    rs.activities.push(active.clone());
    let seed = Block::for_activity("seed".into(), &active, 10 * DAY + 540, 10 * DAY + 600);
    let settings = RepeatSettings {
        unit: Unit::Days,
        interval: 1,
        weekdays: vec![],
        minute: 540,
        duration: 60,
        until_day: Some(12),
    };
    let rplan = rs.plan_repeat(&seed, settings, 1, 10 * DAY, false).unwrap();
    rs.save_repeat(rplan, || "r".into());
    let gens = rs.repeats_in(10 * DAY, 13 * DAY);
    rs.put(gens[0].clone().shifted(30));
    rs.put(gens[1].clone().shifted(30));
    assert!(rs.analyze(13 * DAY).is_empty());

    let mut mixed = Schedule::default();
    mixed.activities.push(active.clone());
    mixed.put(Block::for_activity(
        "l1".into(),
        &active,
        10 * DAY + 540,
        10 * DAY + 600,
    ));
    mixed.put(Block::titled(
        "s1".into(),
        "Work".into(),
        "#369".into(),
        11 * DAY + 540,
        11 * DAY + 600,
    ));
    assert!(mixed.analyze(11 * DAY + 700).is_empty());
}

#[test]
fn recurrence_validation_sparse_lookahead_and_day_scale_ratios() {
    let dir = std::env::temp_dir().join(format!(
        "dawkly-rec-{}-{}",
        std::process::id(),
        chrono::Utc::now().timestamp_nanos_opt().unwrap()
    ));
    let mut store = Store::open_directory(dir.clone()).unwrap();
    let epoch = Local
        .with_ymd_and_hms(1970, 1, 1, 0, 0, 0)
        .single()
        .unwrap();
    let a = Activity {
        id: "a".into(),
        name: "Study".into(),
        color: "#123456".into(),
        profile: Default::default(),
    };
    let tpl = json!({"id":"b","activityId":"a","start":540,"end":600,"color":"#123456"});
    let valid_period = json!({"unit":"days","interval":1,"weekdays":[],"anchorDay":0,"fromDay":0,"minute":540,"duration":DAY});
    let commit = |store: &mut Store, sched: serde_json::Value| {
        let ws: Workspace =
            serde_json::from_value(json!({"schedule": sched, "preferences": {}})).unwrap();
        store.commit_edit(ws, epoch)
    };

    // Period::valid allows up to interval * DAY and rejects self-overlap; standalone template cannot repeat.
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[valid_period]}]})).is_ok());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[{"unit":"days","interval":1,"weekdays":[],"anchorDay":0,"fromDay":0,"minute":540,"duration":DAY + 1}]}]})).is_err());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[{"unit":"weeks","interval":1,"weekdays":[1,3,5],"anchorDay":0,"fromDay":0,"minute":540,"duration":2 * DAY + 1}]}]})).is_err());
    // Period::valid respects first_day week-wrap gap (Sat->Sun gap=1d for Monday first_day=1; Sun->Mon gap=6d/8d).
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[{"unit":"weeks","interval":2,"weekdays":[0,6],"anchorDay":0,"fromDay":0,"minute":540,"duration":6 * DAY}]}]})).is_err());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[{"unit":"weeks","interval":2,"weekdays":[0,1],"anchorDay":0,"fromDay":0,"minute":540,"duration":2 * DAY}]}]})).is_ok());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":2,"template":tpl,"deletedDays":[],"periods":[valid_period]}]})).is_err());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":{"id":"b","activityId":"a","start":540,"end":600,"color":"#123456","note":"x"},"deletedDays":[],"periods":[valid_period]}]})).is_err());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[valid_period, valid_period]}]})).is_err());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[1,1],"periods":[valid_period]}]})).is_err());
    assert!(commit(&mut store, json!({"activities":[a], "blocks":[{"id":"repeat:r:2","activityId":"a","start":2*DAY+540,"end":2*DAY+600,"color":"#123456"}], "series":[{"id":"r","firstDay":1,"template":tpl,"deletedDays":[],"periods":[valid_period]}]})).is_err());
    drop(store);
    let _ = std::fs::remove_dir_all(dir);

    // Sparse lookahead + earlier-minute same-day + DayScale recurring-only & unsupported ratio.
    let sparse: Schedule = serde_json::from_value(json!({
        "activities":[a],
        "blocks":[],
        "series":[{"id":"r","firstDay":1,"deletedDays":[],"template":tpl,
            "periods":[{"unit":"days","interval":40,"weekdays":[],"anchorDay":500,"fromDay":500,"minute":540,"duration":60}]}]
    }))
    .unwrap();
    let tray = sparse.tray_repeats(0);
    assert_eq!(tray.len(), 2);
    assert_eq!(
        (tray[0].start, tray[1].start),
        (500 * DAY + 540, 540 * DAY + 540)
    );

    let seed = Block::for_activity("seed".into(), &a, 10 * DAY + 600, 10 * DAY + 660);
    let mut sc = Schedule::default();
    sc.activities.push(a.clone());
    sc.put(seed.clone());
    let settings = RepeatSettings {
        unit: Unit::Days,
        interval: 1,
        weekdays: vec![],
        minute: 540,
        duration: 60,
        until_day: None,
    };
    let plan = sc
        .plan_repeat(&seed, settings, 0, 10 * DAY + 570, false)
        .unwrap();
    assert_eq!(plan.starts[0], 11 * DAY + 540);
    sc.save_repeat(plan, || "r2".into());
    assert_eq!(sc.repeats_in(12 * DAY, 13 * DAY).len(), 1);

    assert!(
        (DayScale::for_schedule(&sparse, 500 * DAY, 3.).fraction_at(540) - 540. / 1440.).abs()
            < 1e-9
    );
    assert!(
        (DayScale::for_schedule(&sparse, 500 * DAY, 2.).fraction_at(540) - 540. / 1440.).abs()
            > 1e-3
    );
}
