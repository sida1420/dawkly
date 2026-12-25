use dawkly_core::{
    activity::{BlockChange, DurationScope},
    calendar::{edit_clock_range, planned_time, DAY},
    workspace::{AlertMode, Alerts, Schedule},
};
fn sample() -> Schedule {
    serde_json::from_value(serde_json::json!({
 "activities":[{"id":"a","name":"Study","color":"#347660"}],
 "blocks":[{"id":"one","start":540,"end":600,"activityId":"a","color":"#347660"},
 {"id":"two","start":570,"end":615,"activityId":"a","color":"#888888","alerts":{"before":"both","start":"popup","end":"sound","sound":"silent"}},
 {"id":"outside","start":10080,"end":10140,"activityId":"a","color":"#888888"}]
 }))
    .unwrap_or_else(|e| panic!("invalid sample schedule: {e}"))
}
#[test]
fn clock_edits_preserve_whole_days_and_minutes() {
    assert_eq!(
        edit_clock_range((1410, 1510), "08:23", "9:15 am"),
        Some((503, 555))
    );
    assert_eq!(
        edit_clock_range((0, DAY + 60), "11:45 PM", "12:15AM"),
        Some((1425, 2 * DAY + 15))
    );
    assert_eq!(
        edit_clock_range((0, 30), "24:00", "09:00"),
        Some((DAY, DAY + 540))
    );
    assert_eq!(
        edit_clock_range((0, 30), "09:00", "24:00"),
        Some((540, DAY))
    );
    assert_eq!(
        edit_clock_range((540, 540 + DAY), "09:00", "08:00"),
        Some((540, DAY + 480))
    );
    assert_eq!(
        edit_clock_range((540, 540 + DAY), "09:00", "09:00"),
        Some((540, DAY + 540))
    );
    assert_eq!(
        edit_clock_range((540, 540 + 2 * DAY), "09:00", "08:00"),
        Some((540, 2 * DAY + 480))
    );
    assert_eq!(edit_clock_range((0, 30), "24:00", "24:00"), None);
    assert_eq!(edit_clock_range((0, 30), "24:01", "09:00"), None);
    assert_eq!(edit_clock_range((0, 30), "9:3", "09:00"), None);
    assert_eq!(edit_clock_range((0, 30), "12:00 am", "0:00"), None);
}

#[test]
fn activity_default_duration_allows_up_to_one_week_with_clear_error() {
    use dawkly_core::calendar::WEEK;
    let mut s = sample();
    let mut a = s.activities[0].clone();
    a.profile.default_duration = Some(WEEK as u32);
    assert!(s.save_activity(a.clone()).is_ok());
    a.profile.default_duration = Some(WEEK as u32 + 1);
    let err = s.save_activity(a).unwrap_err();
    assert!(err.contains("7 days"), "unexpected error: {err}");
}
#[test]
fn scoped_alerts_preserve_independent_fields_and_color() {
    let mut s = sample();
    let target = s.blocks[0].clone();
    s.change_block(
        &target,
        BlockChange::Alerts(Alerts {
            start: AlertMode::Off,
            ..Default::default()
        }),
        Some(0),
        true,
    );
    assert_eq!(s.blocks[1].alerts().unwrap().start, AlertMode::Off);
    assert_eq!(
        s.activities[0].profile.alerts.as_ref().unwrap().start,
        AlertMode::Off
    );
    assert_eq!(s.blocks[1].alerts().unwrap().before, AlertMode::Both);
    assert_eq!(s.blocks[1].alerts().unwrap().sound, "silent");
    assert!(s.blocks[2].alerts().is_none());
    let alerts = s.blocks[0].alerts().cloned();
    s.change_block(
        &s.blocks[0].clone(),
        BlockChange::Color("#abcdef".into()),
        None,
        false,
    );
    assert_eq!(s.blocks[0].color, "#abcdef");
    assert_eq!(s.blocks[0].alerts(), alerts.as_ref());
    assert_eq!(s.blocks[1].color, "#888888");
    assert_eq!(planned_time(&s.blocks, 0)["a"], 105);
}
#[test]
fn activity_removal_and_duration_scopes() {
    let mut s = sample();
    s.resize(s.blocks[0].clone(), 540, 580, DurationScope::Default);
    s.resize(s.blocks[0].clone(), 540, 590, DurationScope::Last);
    s.resize(s.blocks[0].clone(), 540, 570, DurationScope::Block);
    assert_eq!(s.activities[0].profile.default_duration, Some(40));
    assert_eq!(s.activities[0].profile.last_duration, Some(50));
    let mut duplicate = s.activities[0].clone();
    duplicate.id = "new".into();
    duplicate.name = " ＳＴＵＤＹ ".into();
    assert!(s.save_activity(duplicate.clone()).is_err());
    s.remove_saved_activity("a", 0);
    s.save_activity(duplicate).unwrap();
    assert_eq!(s.activities.len(), 1);
    assert_eq!(s.blocks.len(), 3);
    assert!(s
        .blocks
        .iter()
        .all(|b| b.standalone() && b.profile.title.as_deref() == Some("Study")));
    assert_eq!(s.suggestions("study", &Default::default()).options.len(), 2);
}
#[test]
fn reactions_toggle_and_use_a_bounded_history() {
    let mut s = sample();
    for at in 0..401 {
        let emoji = if at % 2 == 0 { "🇻🇳" } else { "🥳" };
        s.react(s.blocks[0].clone(), emoji, at).unwrap();
    }
    assert_eq!(s.ranked_reactions()[0], "🇻🇳");
    s.react(s.blocks[0].clone(), "🇻🇳", 403).unwrap();
    assert!(s.blocks[0].profile.reaction.is_none());
    assert_eq!(
        serde_json::to_value(&s).unwrap()["reactionChoices"]
            .as_array()
            .unwrap()
            .len(),
        384
    );
    assert!(s.react(s.blocks[0].clone(), " ", 404).is_err());
}
