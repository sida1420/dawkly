use dawkly_core::{
    activity::{Choice, DurationScope},
    calendar::DAY,
    history::{Change, History},
    workspace::{
        recurrence::{RepeatSettings, Unit},
        Activity, Alerts, Block, Schedule, Workspace,
    },
};
use serde_json::json;

fn make_activity(id: &str, name: &str, arch: Option<bool>) -> Activity {
    Activity {
        id: id.into(),
        name: name.into(),
        color: "#347660".into(),
        profile: dawkly_core::workspace::ActivityProfile {
            archived: arch,
            ..Default::default()
        },
    }
}

fn assert_picker_suggestion_tiers() {
    let mut s = Schedule::default();
    s.activities.extend([
        make_activity("a1", "Study", None),
        make_activity("a2", "Study Break", None),
        make_activity("a3", "Deep Study", None),
        make_activity("a4", "Midstudy", None),
        make_activity("a5", "Stdy", None),
        make_activity("a6", "Old Study", Some(true)),
    ]);
    let empty = s.suggestions("", &Default::default());
    assert!(empty.default.is_none());
    assert!(empty
        .options
        .iter()
        .all(|c| !matches!(c, Choice::OneOff(_) | Choice::Create(_))));

    let none = s.suggestions("zzzz", &Default::default());
    assert_eq!(none.default, Some(0));
    assert!(matches!(
        none.options.as_slice(),
        [Choice::OneOff(a), Choice::Create(b)] if a == "zzzz" && b == "zzzz"
    ));

    let tiered = s.suggestions("study", &Default::default());
    let names: Vec<_> = tiered.options.iter().map(Choice::name).collect();
    assert_eq!(
        names,
        [
            "Study",
            "Study Break",
            "Deep Study",
            "Midstudy",
            "study",
            "Stdy"
        ]
    );
    assert!(matches!(tiered.options[4], Choice::OneOff(_)));
    let exact_arch = s.suggestions("old study", &Default::default());
    assert!(matches!(exact_arch.options.first(), Some(Choice::Restore(a)) if a.id == "a6"));
}

fn assert_duration_scopes_and_activity_removal() {
    let mut a = make_activity("x", "Read", None);
    a.profile.last_duration = Some(55);
    assert_eq!(a.suggested_duration(0, &[]), 55);
    a.profile.default_duration = Some(40);
    assert_eq!(a.suggested_duration(0, &[]), 40);
    let mut rs = Schedule::default();
    rs.activities.push(a.clone());
    let b = Block::for_activity("b1".into(), &a, 100, 140);
    rs.put(b.clone());
    rs.resize(b.clone(), 100, 190, DurationScope::Last);
    assert_eq!(
        rs.activity("x").and_then(|act| act.profile.last_duration),
        Some(90)
    );
    assert_eq!(
        rs.activity("x")
            .and_then(|act| act.profile.default_duration),
        Some(40)
    );

    let now = 10 * DAY + 600;
    let seed = Block::for_activity("seed".into(), &a, 10 * DAY + 540, 10 * DAY + 660);
    let settings = RepeatSettings {
        unit: Unit::Days,
        interval: 1,
        weekdays: vec![],
        minute: 540,
        duration: 120,
        until_day: None,
    };
    let Some(plan) = rs.plan_repeat(&seed, settings, 1, 10 * DAY, false) else {
        panic!("expected repeat plan");
    };
    rs.save_repeat(plan, || "r".into());
    rs.remove_saved_activity("x", now);
    assert!(rs.activity("x").is_none());
    assert!(rs.repeats_in(11 * DAY, 15 * DAY).is_empty());
    assert!(rs
        .repeats_in(10 * DAY, 11 * DAY)
        .iter()
        .all(|b| b.standalone()));
    assert!(rs
        .blocks
        .iter()
        .all(|b| b.standalone() && b.profile.title.as_deref() == Some("Read")));
}

fn assert_history_scrub_sound() {
    let mut w = Workspace {
        schedule: Default::default(),
        preferences: json!({}),
    };
    let mut h = History::default();
    let mk_ws = |id: &str| {
        let mut s = Schedule::default();
        let mut b = Block::titled(id.into(), "S".into(), "#123456".into(), 60, 120);
        b.profile.alerts = Some(Alerts {
            sound: "custom:7".into(),
            ..Default::default()
        });
        s.put(b);
        Workspace {
            schedule: s,
            preferences: json!({}),
        }
    };
    h.accept(&mut w, Change::Edit, mk_ws("b1"), None);
    h.accept(&mut w, Change::Edit, mk_ws("b2"), None);
    let Some(undo_sched) = h.target(Change::Undo).cloned() else {
        panic!("expected undo target");
    };
    let undo_t = Workspace {
        schedule: undo_sched,
        preferences: json!({}),
    };
    h.accept(&mut w, Change::Undo, undo_t, None);
    h.scrub_sound("custom:7");
    let Some(redo_sound) = h
        .target(Change::Redo)
        .and_then(|s| s.blocks[0].profile.alerts.as_ref())
        .map(|alerts| alerts.sound.as_str())
    else {
        panic!("expected redo block alerts");
    };
    assert_eq!(redo_sound, "default");

    h.accept(&mut w, Change::Edit, mk_ws("b3"), None);
    h.scrub_sound("custom:7");
    let Some(undo_sound) = h
        .target(Change::Undo)
        .and_then(|s| s.blocks[0].profile.alerts.as_ref())
        .map(|alerts| alerts.sound.as_str())
    else {
        panic!("expected undo block alerts");
    };
    assert_eq!(undo_sound, "default");
}

fn assert_analyze_week_windows() {
    let a = make_activity("x", "Read", None);
    let mut sa = Schedule::default();
    for d in [1, 2, 3] {
        sa.put(Block::titled(
            format!("s{d}"),
            "Solo".into(),
            "#347660".into(),
            d * DAY + 540,
            d * DAY + 600,
        ));
    }
    assert!(sa.analyze_week(3 * DAY + 700, 1, 0).is_empty());

    let mut win = Schedule::default();
    win.activities.push(a.clone());
    win.put(Block::for_activity("old".into(), &a, 540, 600));
    win.put(Block::for_activity(
        "cur".into(),
        &a,
        22 * DAY + 540,
        22 * DAY + 600,
    ));
    assert!(win.analyze_week(22 * DAY + 700, 1, 21 * DAY).is_empty());

    let mut win2 = Schedule::default();
    win2.activities.push(a);
    win2.put(Block::for_activity(
        "p1".into(),
        &win2.activities[0],
        10 * DAY + 540,
        10 * DAY + 600,
    ));
    win2.put(Block::for_activity(
        "p2".into(),
        &win2.activities[0],
        17 * DAY + 540,
        17 * DAY + 600,
    ));
    assert_eq!(win2.analyze_week(10 * DAY + 700, 1, 14 * DAY).len(), 1);
    assert!(win2.analyze_week(10 * DAY + 700, 1, 0).is_empty());
}

#[test]
fn activity_suggestions_durations_scrub_sound_and_analyze_windows() {
    // 1. Picker suggestion tiers: empty vs unmatched (OneOff + Create) vs exact/prefix/word/substring/typo.
    assert_picker_suggestion_tiers();
    // 2 & 3. suggested_duration precedence, DurationScope::Last, and remove_saved_activity.
    assert_duration_scopes_and_activity_removal();
    // 4. History::scrub_sound rewrites undo and redo snapshots.
    assert_history_scrub_sound();
    // 5. analyze_week rejects standalone patterns and enforces 21-day lookback & week+7 lookahead.
    assert_analyze_week_windows();
}
