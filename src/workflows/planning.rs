use super::*;

#[test]
fn shift_click_skips_the_dialog_even_while_saving() {
    with_app(|a| {
        send(a, Message::Week(2));
        send(a, Message::Planning);
        send(a, Message::CopyHover(true));
        send(a, Message::QuickCopy);
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::CopyWeek);
        let count = a.grid.ghosts.len();
        assert!(count > 0);
        send(a, Message::Cancel);
        send(a, Message::CopyHover(true));
        send(a, Message::Shift(true));
        let copy = a.update(Message::QuickCopy);
        assert!(a.editor.is_none() && a.session.pending);
        drain(a, copy);
        assert_eq!(a.grid.blocks.len(), count);
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::QuickCopy);
        assert_eq!(a.grid.blocks.len(), count);
        send(a, Message::History(false));
        assert!(a.grid.blocks.is_empty());
    });
}

#[test]
fn previous_week_preview_requires_shift_and_quick_copy_is_undoable() {
    with_app(|a| {
        // The demo has a dense schedule next week. The following week is empty.
        send(a, Message::Week(2));
        let before = a.grid.blocks.len();
        send(a, Message::Planning);
        send(a, Message::CopyHover(true));
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::Shift(true));
        let n = a.grid.ghosts.len();
        assert!(n > 0);
        send(a, Message::Shift(false));
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::Shift(true));
        assert_eq!(a.grid.ghosts.len(), n);
        send(a, key(Named::Escape));
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::Shift(true));
        send(a, Message::CopyHover(true));
        assert_eq!(a.grid.ghosts.len(), n);
        send(a, Message::CopyHover(false));
        assert!(a.grid.ghosts.is_empty());
        assert_eq!(a.grid.blocks.len(), before);
        send(a, Message::Shift(true));
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::Shift(false));
        send(a, key(Named::Tab));
        send(a, Message::Shift(true));
        assert_eq!(a.grid.ghosts.len(), n);
        let copy = a.update(Message::Key(Key::Named(Named::Enter), Modifiers::SHIFT));
        assert!(a.session.pending && a.editor.is_none());
        drain(a, copy);
        assert_eq!(a.grid.blocks.len(), before + n);
        assert!(a.grid.ghosts.is_empty() && a.editor.is_none());
        send(a, Message::History(false));
        assert_eq!(a.grid.blocks.len(), before);
    });
}

#[test]
fn cancelled_date_transfer_restores_group_and_resize_matches_preview() {
    with_app(|a| {
        send(a, Message::Group(vec![1, 0]));
        let origin = a.grid.week;
        send(a, Message::Panel(Panel::Transfer));
        send(a, Message::Target(editor::transfer::Input::Offset(7)));
        assert_eq!(a.grid.week, origin + WEEK);
        assert_eq!(a.grid.ghosts.len(), 2);
        send(a, key(Named::Escape));
        assert_eq!(a.grid.week, origin);
        assert_eq!(a.grid.selected, [1, 0]);
        assert!(a.grid.ghosts.is_empty());
        let b = a.grid.blocks[0].clone();
        send(a, Message::Select(0, timetable::CardPart::Activity));
        let resize = timetable::DropPlan::Resize(0, b.start, b.end + 30);
        send(a, Message::Drag(Some(resize.clone())));
        assert_eq!(a.grid.ghosts[0].end, b.end + 30);
        assert_eq!(a.grid.blocks[0], b);
        send(a, Message::Drag(None));
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::Drag(Some(resize.clone())));
        let preview = a.grid.ghosts.clone();
        let save = a.update(Message::Drop(resize));
        assert!(a.session.pending);
        assert_eq!(a.grid.ghosts, preview);
        drain(a, save);
        assert!(a.grid.ghosts.is_empty());
        assert_eq!(a.grid.blocks[0].end, b.end + 30);
        send(a, Message::History(false));
        assert_eq!(a.grid.blocks[0], b);
    });
}

#[test]
fn week_turn_cancel_restores_view_and_defers_planning() {
    use dawkly_core::calendar::{DAY, WEEK};
    with_app(|a| {
        let week = a.grid.week;
        send(a, key(Named::Home));
        a.grid.restore_view((2., 700));
        let view = a.grid.saved_view();
        let target = (week + 2 * WEEK) / DAY;
        for end in [Message::AbortGesture, Message::Blur(window::Id::unique())] {
            send(a, Message::BeginGesture);
            send(a, Message::DragWeek(week + WEEK));
            send(
                a,
                Message::Runtime(runtime::Event::Plan(Some(dawkly_core::scheduler::Prompt {
                    target,
                    open: true,
                    can_snooze: true,
                }))),
            );
            assert_eq!(a.grid.week, week + WEEK);
            assert!(a.runtime.prompt.is_none());
            send(a, end);
            assert_eq!(a.grid.week, week);
            assert_eq!(a.grid.saved_view(), view);
            assert_eq!(a.grid.selected, [0]);
            assert_eq!(a.grid.focus, Some(0));
            assert_eq!(a.runtime.prompt.take().unwrap().target, target);
        }
        send(a, Message::BeginGesture);
        send(
            a,
            Message::Runtime(runtime::Event::Plan(Some(dawkly_core::scheduler::Prompt {
                target,
                open: true,
                can_snooze: true,
            }))),
        );
        send(a, Message::Slot(week + 480, false));
        assert_eq!(a.grid.slot, Some(week + 480));
        assert_eq!(a.runtime.prompt.as_ref().unwrap().target, target);
        send(a, Message::PlanWeek);
        assert_eq!(a.grid.week, target * DAY);
    });
}

#[test]
fn repeat_keyboard_and_copy_filters_follow_week_start() {
    with_app(|a| {
        for first in [0, 1] {
            a.session.data.preferences["firstDay"] = first.into();
            send(a, key(Named::Home));
            send(a, Message::Panel(Panel::Repeat));
            let alt = |s: &str| Message::Key(Key::Character(s.into()), Modifiers::ALT);
            send(a, alt("w"));
            let checked = |a: &App| {
                a.editor
                    .as_ref()
                    .unwrap()
                    .repeat
                    .as_ref()
                    .unwrap()
                    .weekdays
                    .contains(&first)
            };
            let before = checked(a);
            send(a, alt("1"));
            assert_ne!(before, checked(a));
            send(a, alt("u"));
            assert!(a.editor.as_ref().unwrap().picker.is_some());
            send(a, key(Named::Escape));
            send(a, key(Named::Escape));
            send(a, Message::Panel(Panel::CopyWeek));
            send(a, key(Named::Tab));
            send(a, key(Named::Space));
            assert!(!a.editor.as_ref().unwrap().days[0]);
            assert!(a.title(window::Id::unique()).ends_with(if first == 1 {
                "Monday unchecked"
            } else {
                "Sunday unchecked"
            }));
            send(a, key(Named::Escape));
        }
    });
}

#[test]
fn analyze_requires_save_and_keeps_planned_blocks_independent() {
    use dawkly_core::calendar::DAY;
    use dawkly_core::workspace::{Activity, Block, Schedule};
    with_app(|app| {
        let today = now().div_euclid(DAY);
        let mut schedule = Schedule::default();
        let activity = Activity {
            id: "act".into(),
            name: "Practice".into(),
            color: "#347660".into(),
            profile: Default::default(),
        };
        schedule.activities.push(activity.clone());
        for age in [4, 1, -2] {
            let start = (today - age) * DAY + 540;
            schedule.put(Block::for_activity(
                format!("b{age}"),
                &activity,
                start,
                start + 45,
            ));
        }
        app.session.data.schedule = schedule.clone();
        app.grid.refresh(&schedule);
        send(app, Message::Panel(Panel::Suggestions));
        send(app, Message::Cancel);
        assert_eq!(app.session.data.schedule, schedule);
        send(app, Message::Panel(Panel::Suggestions));
        for (cancel, finish) in [(true, Message::Cancel), (false, Message::Save)] {
            send(app, Message::Suggest("b-2".into()));
            let e = app.editor.as_ref().unwrap();
            assert_eq!(e.panel, Panel::Repeat);
            assert_eq!(e.analysis.as_ref().unwrap().panel, Panel::Suggestions);
            assert_eq!(e.every, "3");
            assert_eq!(
                app.repeat_plan(e).unwrap().starts,
                [5, 8, 11].map(|d| (today + d) * DAY + 540)
            );
            assert_eq!(app.session.data.schedule, schedule);
            send(app, finish);
            assert_eq!(app.editor.as_ref().unwrap().panel, Panel::Suggestions);
            assert!(app.grid.ghosts.is_empty());
            if cancel {
                assert_eq!(app.session.data.schedule, schedule);
            }
        }
        send(app, Message::Cancel);
        assert!(app.editor.is_none());
        let s = &app.session.data.schedule;
        assert_eq!(s.blocks, schedule.blocks);
        assert_eq!(
            s.repeats_in(today * DAY, (today + 12) * DAY)
                .iter()
                .map(|b| b.start)
                .collect::<Vec<_>>(),
            [5, 8, 11].map(|d| (today + d) * DAY + 540)
        );
        assert!(s.analyze(now()).is_empty());
        let series = s.repeats_in(today * DAY, (today + 12) * DAY)[0]
            .profile
            .series_id
            .clone()
            .unwrap();
        send(app, Message::Panel(Panel::Suggestions));
        send(app, Message::BreakRepeat(series));
        assert_eq!(app.editor.as_ref().unwrap().panel, Panel::Suggestions);
        assert_eq!(app.session.data.schedule, schedule);
        send(app, Message::Cancel);
        send(app, Message::History(false));
        assert_eq!(
            app.session
                .data
                .schedule
                .repeats_in(today * DAY, (today + 12) * DAY)
                .len(),
            3
        );
        send(app, Message::History(false));
        assert_eq!(app.session.data.schedule, schedule);
    });
}

#[test]
fn repeat_preview_matches_visible_changes_without_stacking_old_slots() {
    use dawkly_core::{
        calendar::DAY,
        workspace::{recurrence::Unit, Activity, Block, Schedule},
    };
    with_app(|a| {
        let start = (now().div_euclid(DAY) + 1) * DAY + 540;
        let mut s = Schedule::default();
        let activity = Activity {
            id: "act".into(),
            name: "Practice".into(),
            color: "#347660".into(),
            profile: Default::default(),
        };
        s.activities.push(activity.clone());
        let b = Block::for_activity("a".into(), &activity, start, start + 60);
        let mut settings = s.repeat_settings(&b);
        settings.unit = Unit::Days;
        settings.weekdays.clear();
        let plan = s.plan_repeat(&b, settings, 1, now(), false).unwrap();
        s.save_repeat(plan, || "daily".into());
        let generated = s.repeats_in(start, start + 7 * DAY);
        s.put(generated[0].shifted(30));
        s.remove_block(&generated[1]);
        a.session.data.schedule = s.clone();
        a.grid.week = start.div_euclid(DAY) * DAY;
        a.grid.refresh(&s);
        a.grid.selected = vec![0];
        send(a, Message::Panel(Panel::Repeat));
        assert!(a.grid.ghosts.is_empty(), "unchanged repeat duplicated");
        send(a, Message::End("10:15".into()));
        let mut expected = s.clone();
        expected.save_repeat(a.repeat_plan(a.editor.as_ref().unwrap()).unwrap(), || {
            "new".into()
        });
        let mut changed = expected.in_range(a.grid.week, a.grid.week + 7 * DAY);
        changed.retain(|b| {
            !a.grid
                .blocks
                .iter()
                .any(|old| old.id == b.id && old.start == b.start && old.end == b.end)
        });
        assert_eq!(changed.len(), 5);
        assert_eq!(a.grid.ghosts, changed);
        send(a, Message::Cancel);
        assert!(a.grid.ghosts.is_empty());
        assert_eq!(a.session.data.schedule, s);
    });
}

#[test]
fn break_hover_previews_only_removed_occurrences() {
    use dawkly_core::calendar::DAY;
    use dawkly_core::workspace::{recurrence::Unit, Activity, Block, Schedule};
    with_app(|a| {
        let at = now();
        let start = (at.div_euclid(DAY) + 1) * DAY + 540;
        let mut s = Schedule::default();
        let activity = Activity {
            id: "act".into(),
            name: "Daily".into(),
            color: "#347660".into(),
            profile: Default::default(),
        };
        s.activities.push(activity.clone());
        let b = Block::for_activity("a".into(), &activity, start, start + 60);
        let mut settings = s.repeat_settings(&b);
        settings.unit = Unit::Days;
        settings.weekdays.clear();
        let plan = s.plan_repeat(&b, settings, 1, at, true).unwrap();
        s.save_repeat(plan, || "daily".into());
        let slots = s.repeats_in(start, start + 7 * DAY);
        s.put(slots[0].shifted(30));
        s.put(slots[1].shifted(30));
        a.session.data.schedule = s.clone();
        a.grid.week = start.div_euclid(DAY) * DAY;
        a.grid.refresh(&s);
        send(a, Message::Panel(Panel::Suggestions));
        send(a, Message::PreviewBreak(Some("daily".into())));
        let mut after = s.clone();
        after.break_repeat("daily", at);
        let kept = after.in_range(a.grid.week, a.grid.week + 7 * DAY);
        assert_eq!(kept.len(), 2);
        let removed = a
            .grid
            .blocks
            .iter()
            .filter(|b| !kept.iter().any(|k| k.id == b.id))
            .cloned()
            .collect::<Vec<_>>();
        assert!(!removed.is_empty());
        assert_eq!(a.grid.ghosts, removed);
        assert_eq!(a.session.data.schedule, s);
        send(a, Message::PreviewBreak(None));
        assert!(a.grid.ghosts.is_empty());
        send(a, Message::PreviewBreak(Some("daily".into())));
        send(a, Message::Cancel);
        assert!(a.grid.ghosts.is_empty());
        assert_eq!(a.session.data.schedule, s);
    });
}
