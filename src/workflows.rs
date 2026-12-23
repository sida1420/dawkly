//! Exercise the real editor/update path, including asynchronous SQLite commits.
use super::*;
use iced::futures::StreamExt;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced_runtime::{task::into_stream, Action};

pub(crate) fn with_app(test: impl FnOnce(&mut App)) {
    let dir = std::env::temp_dir().join(session::id());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _enter = rt.enter();
    let (mut app, _) = start(Session::open_at(dir.clone(), true).unwrap(), Task::none());
    test(&mut app);
    drop(app);
    std::fs::remove_dir_all(dir).unwrap();
}
fn send(app: &mut App, msg: Message) {
    let task = app.update(msg);
    drain(app, task);
}
fn drain(app: &mut App, task: Task<Message>) {
    if let Some(mut stream) = into_stream(task) {
        while let Some(action) = tokio::runtime::Handle::current().block_on(stream.next()) {
            if let Action::Output(msg) = action {
                send(app, msg);
            }
        }
    }
    assert!(!app.session.pending);
    assert!(app.error.is_none(), "{:?}", app.error);
}
fn key(k: Named) -> Message {
    Message::Key(Key::Named(k), Modifiers::empty())
}

#[test]
fn slot_uses_saved_duration_but_drag_keeps_range_and_selection() {
    with_app(|a| {
        let t = a.grid.week + 7 * 60;
        let saved = &mut a.session.data.schedule.activities[0];
        saved.profile.default_duration = Some(35);
        let id = saved.id.clone();
        send(a, Message::Slot(t, true));
        send(a, Message::AddHere);
        send(a, Message::Choose(id.clone()));
        assert!(a.editor.is_none());
        let b = &a.grid.blocks[a.grid.selected[0]];
        assert_eq!((b.start, b.end), (t, t + 35));
        send(a, Message::Duplicate);
        let copy = a.grid.blocks[a.grid.selected[0]].id.clone();
        send(a, Message::Delete);
        assert!(!a.grid.blocks.iter().any(|b| b.id == copy));
        assert!(a
            .grid
            .blocks
            .iter()
            .any(|b| b.start == t && b.end == t + 35));
        send(a, Message::Drop(timetable::DropPlan::Create(t, t + 95)));
        send(a, Message::Choose(id));
        let b = &a.grid.blocks[a.grid.selected[0]];
        assert_eq!((b.start, b.end), (t, t + 95));
    });
}
#[test]
fn picker_confirm_edits_without_closing_and_cancel_discards_draft() {
    with_app(|a| {
        send(a, key(Named::Home));
        send(a, key(Named::Enter));
        send(a, Message::Name("Side".into()));
        send(a, Message::ConfirmChoice);
        assert_eq!(a.editor.as_ref().unwrap().name, "Side project");
        send(a, key(Named::Escape));
        let n = a.grid.blocks.len();
        send(a, Message::Slot(a.grid.week + 300, false));
        send(a, Message::AddHere);
        send(a, key(Named::ArrowDown));
        assert_eq!(a.editor.as_ref().unwrap().marked, Some(0));
        assert_eq!(a.grid.ghosts.len(), 1);
        send(a, key(Named::Escape));
        assert!(a.grid.ghosts.is_empty());
        assert_eq!(a.grid.blocks.len(), n);
    });
}
#[test]
fn library_undo_is_scoped_and_picker_learning_follows_history() {
    with_app(|a| {
        send(a, Message::Slot(a.grid.week + 500, false));
        send(a, Message::AddHere);
        send(a, Message::Name("Deep study".into()));
        send(a, Message::ConfirmChoice);
        assert!(a.session.scores.contains_key("deep study"));
        send(a, Message::Panel(Panel::Settings));
        let saved = a.session.data.schedule.activities[0].id.clone();
        send(a, Message::History(false));
        assert!(a.session.data.schedule.activity(&saved).is_some());
        send(a, Message::Library(saved.clone(), false));
        assert_eq!(
            a.session
                .data
                .schedule
                .activity(&saved)
                .unwrap()
                .profile
                .archived,
            Some(true)
        );
        send(a, Message::History(false));
        assert_ne!(
            a.session
                .data
                .schedule
                .activity(&saved)
                .unwrap()
                .profile
                .archived,
            Some(true)
        );
        assert!(a
            .editor
            .as_ref()
            .is_some_and(|e| e.panel == Panel::Settings));
        send(a, Message::Cancel);
        send(a, Message::History(false));
        assert!(!a.session.scores.contains_key("deep study"));
        send(a, Message::History(true));
        assert!(a.session.scores.contains_key("deep study"));
    });
}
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
fn description_caret_is_not_an_override_and_multiline_text_survives_reopening() {
    with_app(|a| {
        send(a, key(Named::Home));
        send(a, key(Named::Enter));
        send(
            a,
            Message::Description(text_editor::Action::Move(text_editor::Motion::End)),
        );
        assert!(!a.editor.as_ref().unwrap().written);
        send(
            a,
            Message::Description(text_editor::Action::Edit(text_editor::Edit::Enter)),
        );
        for c in "https://example.org/notes".chars() {
            send(
                a,
                Message::Description(text_editor::Action::Edit(text_editor::Edit::Insert(c))),
            );
        }
        let expected = a.editor.as_ref().unwrap().description.text();
        assert!(expected.contains('\n'));
        send(a, Message::Save);
        assert_eq!(
            a.first_link().unwrap().as_str(),
            "https://example.org/notes"
        );
        send(a, key(Named::Enter));
        assert_eq!(a.editor.as_ref().unwrap().description.text(), expected);
    });
}

#[test]
fn clock_preference_applies_to_planning_repeat_and_transfer_without_changing_times() {
    with_app(|a| {
        send(a, Message::Panel(Panel::Settings));
        send(
            a,
            Message::Preference(Preference::Set("clock", "12".into())),
        );
        assert!(a.editor.as_ref().unwrap().planning_time.ends_with("M"));
        send(a, Message::Cancel);
        send(a, key(Named::Home));
        let b = &a.grid.blocks[a.grid.selected[0]];
        let time = a.grid.time(b.start.rem_euclid(dawkly_core::calendar::DAY));
        let expected = (b.start, b.end);
        for panel in [Panel::Repeat, Panel::Transfer, Panel::Time] {
            send(a, Message::Panel(panel));
            let e = a.editor.as_ref().unwrap();
            if let Some(t) = &e.transfer {
                assert_eq!(t.time, time)
            } else {
                assert_eq!(e.start, time);
                assert_eq!(e.interval(), Some(expected));
            }
            send(a, Message::Cancel);
        }
    });
}
#[test]
fn note_cancel_and_commit_preserve_the_reaction_and_support_undo() {
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        send(a, Message::Context(i));
        send(a, Message::React("👍".into()));
        let before = a.grid.blocks[i].clone();
        assert_eq!(before.profile.reaction.as_deref(), Some("👍"));
        let corner = timetable::Corner(i, a.grid.week);
        let open = |app: &mut App| {
            send(app, Message::CornerEdit(corner, false));
            assert!(app.editor.is_none());
            send(app, Message::CornerEdit(corner, false));
            assert_eq!(app.editor.as_ref().unwrap().panel, Panel::Note);
        };
        let insert = |c| Message::Edit(text_editor::Action::Edit(text_editor::Edit::Insert(c)));
        open(a);
        send(a, insert('X'));
        send(a, key(Named::Escape));
        assert_eq!(a.grid.blocks[i], before);
        open(a);
        for c in "Bring notes 📚".chars() {
            send(a, insert(c));
        }
        send(a, Message::Save);
        assert_eq!(
            a.grid.blocks[i].profile.note.as_deref(),
            Some("Bring notes 📚")
        );
        assert_eq!(a.grid.blocks[i].profile.reaction, before.profile.reaction);
        send(a, Message::Hover(Some(corner), Some(corner)));
        send(a, Message::CornerEdit(corner, true));
        send(a, Message::CornerEdit(corner, true));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Emoji);
        assert!(a.grid.corner.is_none());
        send(a, Message::Cancel);
        open(a);
        assert_eq!(a.editor.as_ref().unwrap().note.text(), "Bring notes 📚");
        send(a, Message::Cancel);
        send(a, Message::History(false));
        assert_eq!(a.grid.blocks[i], before);
    });
}

#[test]
fn exact_minute_picker_and_custom_color_are_independent_changes() {
    use editor::datetime::{Input, Picker, Target};
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        let old = a.grid.blocks[i].clone();
        send(a, key(Named::F2));
        send(
            a,
            Message::Picker(Input::Show(Picker::Clock(Target::Start, 510))),
        );
        send(a, key(Named::ArrowRight));
        send(a, key(Named::Enter));
        assert_eq!(a.editor.as_ref().unwrap().start, "08:31");
        assert_eq!(a.grid.blocks[i], old);
        send(a, Message::Save);
        let timed = a.grid.blocks[i].clone();
        assert_eq!(timed.start, old.start + 1);
        assert_eq!(timed.end, old.end);
        send(a, Message::Panel(Panel::Color));
        send(a, Message::Field(editor::Field::Hex("#f78".into())));
        send(a, Message::Save);
        assert_eq!(a.grid.blocks[i].color.to_lowercase(), "#ff7788");
        assert_eq!(a.grid.blocks[i].profile.alerts, timed.profile.alerts);
        send(a, Message::History(false));
        assert_eq!(a.grid.blocks[i], timed);
    });
}
#[test]
fn activation_uses_focus_and_double_click_respects_the_time_row() {
    with_app(|a| {
        send(a, key(Named::Home));
        send(
            a,
            Message::Key(Key::Named(Named::ArrowDown), Modifiers::CTRL),
        );
        assert_eq!(a.grid.selected, [0]);
        send(a, key(Named::Enter));
        assert_eq!(a.grid.selected, [1]);
        assert_eq!(a.editor.as_ref().unwrap().range.0, a.grid.blocks[1].start);
        send(a, key(Named::Escape));
        for _ in 0..2 {
            send(a, Message::Select(1, timetable::CardPart::Time));
        }
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Time);
    });
}
#[test]
fn settings_survive_reselection_and_menu_reset_is_local() {
    with_app(|a| {
        let original = a.session.data.schedule.clone();
        send(a, Message::Panel(Panel::Settings));
        for (key, value) in [
            ("snap", serde_json::json!(30)),
            ("snap", serde_json::json!(30)),
            ("clock", "12".into()),
            ("firstDay", 0.into()),
            ("planningDay", 4.into()),
            ("planningAction", "notification".into()),
        ] {
            send(a, Message::Preference(Preference::Set(key, value)));
            assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Settings);
        }
        send(
            a,
            Message::Field(editor::Field::PlanningTime("7:35 PM".into())),
        );
        send(a, Message::Save);
        send(a, Message::Save);
        send(a, Message::Preference(Preference::ToggleAction("color")));
        assert!(editor::settings::hidden(
            &a.session.data.preferences,
            "color"
        ));
        send(
            a,
            Message::Preference(Preference::Set("hiddenBlockActions", serde_json::json!([]))),
        );
        assert!(!editor::settings::hidden(
            &a.session.data.preferences,
            "color"
        ));
        assert_eq!(a.session.data.preferences["planningTime"], "19:35");
        assert!(a.grid.twelve);
        assert_eq!(a.grid.snap, 30);
        send(a, Message::Panel(Panel::Reset));
        send(a, Message::Cancel);
        assert_eq!(a.grid.snap, 30);
        send(a, Message::Panel(Panel::Reset));
        send(a, Message::Save);
        assert_eq!(a.grid.snap, 15);
        assert!(!a.grid.twelve);
        assert_eq!(a.session.first_day(), 1);
        assert!(a.session.data.schedule == original);
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Settings);
    })
}
#[test]
fn activity_icon_picker_is_a_draft_until_saved() {
    with_app(|a| {
        send(a, key(Named::Home));
        send(a, key(Named::Enter));
        send(a, Message::Field(editor::Field::ToggleIcons));
        send(a, key(Named::Escape));
        assert!(!a.editor.as_ref().unwrap().icons_open);
        let id = a.grid.blocks[a.grid.selected[0]].activity_id.clone();
        send(a, Message::Field(editor::Field::ToggleIcons));
        let title = a.editor.as_ref().unwrap().name.clone();
        send(
            a,
            Message::Field(editor::Field::IconQuery("vietnam".into())),
        );
        assert_eq!(a.editor.as_ref().unwrap().name, title);
        send(a, Message::Field(editor::Field::Icon("🇻🇳".into())));
        assert!(!a.editor.as_ref().unwrap().icons_open);
        send(a, Message::Save);
        send(a, Message::Panel(Panel::Settings));
        send(a, Message::Activity(Some(id.clone())));
        assert_eq!(a.editor.as_ref().unwrap().icon.as_deref(), Some("🇻🇳"));
        send(a, Message::Field(editor::Field::Icon("".into())));
        send(a, Message::Save);
        assert!(a
            .session
            .data
            .schedule
            .activity(&id)
            .unwrap()
            .profile
            .icon
            .is_none());
    });
}
#[test]
fn context_editors_keep_the_click_anchor() {
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        let point = iced::Rectangle::new(iced::Point::new(530., 180.), iced::Size::ZERO);
        for panel in [
            Panel::Details,
            Panel::Alerts,
            Panel::Time,
            Panel::Color,
            Panel::Repeat,
            Panel::Transfer,
            Panel::Emoji,
        ] {
            send(a, Message::At(point, Box::new(Message::Context(i))));
            send(a, Message::Panel(panel));
            assert_eq!(a.editor.as_ref().unwrap().anchor, Some(point));
            send(a, Message::Cancel);
            a.cancel();
        }
    });
}
#[test]
fn menu_description_is_local_cancelable_and_undoable() {
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        let original = a.grid.blocks[i].clone();
        let activities = a.session.data.schedule.activities.clone();
        for commit in [false, true] {
            send(a, Message::Context(i));
            send(a, Message::Panel(Panel::MenuDescription));
            send(
                a,
                Message::Description(text_editor::Action::Edit(text_editor::Edit::Insert('!'))),
            );
            send(
                a,
                if commit {
                    Message::Save
                } else {
                    key(Named::Escape)
                },
            );
            assert_eq!(
                a.grid.blocks[i].profile.description != original.profile.description,
                commit
            );
            assert_eq!(a.session.data.schedule.activities, activities);
        }
        send(a, Message::History(false));
        assert_eq!(
            a.grid.blocks[i].profile.description,
            original.profile.description
        );
    });
}
#[test]
fn menu_description_survives_activity_switch() {
    for value in ["", "Local override"] {
        with_app(|a| {
            send(a, key(Named::Home));
            let i = a.grid.selected[0];
            send(a, Message::Context(i));
            send(a, Message::Panel(Panel::MenuDescription));
            let e = a.editor.as_mut().unwrap();
            e.description = text_editor::Content::with_text(value);
            e.written = true;
            send(a, Message::Save);
            send(a, key(Named::Enter));
            send(a, Message::Choose("coding".into()));
            assert_eq!(a.editor.as_ref().unwrap().description.text(), value);
            send(a, Message::Save);
            assert_eq!(a.grid.blocks[i].profile.description.as_deref(), Some(value));
        });
    }
}
#[test]
fn menu_description_commits_before_another_action() {
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        send(a, Message::Context(i));
        send(a, Message::Panel(Panel::MenuDescription));
        send(
            a,
            Message::Description(text_editor::Action::Edit(text_editor::Edit::Insert('!'))),
        );
        let expected = a.editor.as_ref().unwrap().description.text();
        send(a, Message::Panel(Panel::Details));
        let e = a.editor.as_ref().unwrap();
        assert_eq!(e.panel, Panel::Details);
        assert_eq!(e.description.text(), expected);
    });
}
#[test]
fn typed_titles_and_color_drafts_are_block_local() {
    with_app(|a| {
        let before = a.session.data.schedule.activities.clone();
        let start = a.grid.week + 230;
        send(
            a,
            Message::Drop(timetable::DropPlan::Create(start, start + 60)),
        );
        send(a, Message::Name("Private errand".into()));
        send(a, Message::ConfirmChoice);
        let i = a.grid.selected[0];
        assert!(a.grid.blocks[i].standalone());
        assert_eq!(a.grid.name(&a.grid.blocks[i]), "Private errand");
        let original = a.grid.blocks[i].color.clone();
        for save in [false, true] {
            send(a, Message::Panel(Panel::Color));
            send(a, Message::Field(editor::Field::Color("#abcdef".into())));
            assert!(a
                .grid
                .color_for(&a.grid.blocks[i])
                .eq_ignore_ascii_case("#abcdef"));
            assert_eq!(a.grid.blocks[i].color, original);
            send(a, if save { Message::Save } else { Message::Cancel });
            if !save {
                assert_eq!(a.grid.color_for(&a.grid.blocks[i]), original);
            }
        }
        assert!(a.grid.blocks[i].color.eq_ignore_ascii_case("#abcdef"));
        send(a, Message::Panel(Panel::Details));
        send(a, Message::Name("Renamed errand".into()));
        send(a, Message::Save);
        assert_eq!(a.grid.name(&a.grid.blocks[i]), "Renamed errand");
        assert_eq!(a.session.data.schedule.activities, before);
    });
}
#[test]
fn saving_unconfirmed_prefix_keeps_the_literal_title() {
    with_app(|a| {
        let before = a.session.data.schedule.activities.clone();
        send(a, key(Named::Home));
        send(a, key(Named::Enter));
        send(a, Message::Name("Side".into()));
        send(a, Message::Field(editor::Field::Icon("🌍".into())));
        send(a, Message::Save);
        let b = &a.grid.blocks[a.grid.selected[0]];
        assert_eq!(b.profile.title.as_deref(), Some("Side"));
        assert_eq!(b.profile.icon.as_deref(), Some("🌍"));
        assert_eq!(a.session.data.schedule.activities, before);
    });
}
#[test]
fn nested_popups_dismiss_to_the_same_parent() {
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        send(a, Message::Context(i));
        send(a, Message::Panel(Panel::Emoji));
        assert!(a.editor.as_ref().unwrap().reactions_open);
        send(a, key(Named::Escape));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Menu);
        assert!(!a.editor.as_ref().unwrap().reactions_open);
        send(a, Message::Panel(Panel::Color));
        send(a, Message::Field(editor::Field::CustomColor));
        assert!(a.editor.as_ref().unwrap().hsv.is_some());
        send(a, key(Named::Escape));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Color);
        assert!(a.editor.as_ref().unwrap().hsv.is_none());
    });
}
#[test]
fn inline_activity_creation_is_explicit_in_both_pickers() {
    with_app(|a| {
        let n = a.session.data.schedule.activities.len();
        let t = a.grid.week + 80;
        send(a, Message::Drop(timetable::DropPlan::Create(t, t + 45)));
        send(a, Message::Name("Morning sketches".into()));
        send(a, key(Named::Tab));
        send(a, Message::ConfirmChoice);
        assert_eq!(a.session.data.schedule.activities.len(), n + 1);
        let first = a.grid.selected[0];
        assert_eq!(a.grid.name(&a.grid.blocks[first]), "Morning sketches");
        assert!(!a.grid.blocks[first].standalone());
        send(a, Message::Panel(Panel::Details));
        send(a, Message::Name("After lunch".into()));
        send(a, Message::HighlightChoice(1));
        send(a, Message::ConfirmChoice);
        assert_eq!(a.session.data.schedule.activities.len(), n + 1);
        send(a, Message::Save);
        assert_eq!(a.session.data.schedule.activities.len(), n + 2);
        assert_eq!(a.grid.name(&a.grid.blocks[first]), "After lunch");
        send(a, Message::History(false));
        assert_eq!(a.session.data.schedule.activities.len(), n + 1);
    })
}
#[test]
fn tray_mute_duration_is_a_dismissible_child() {
    with_app(|a| {
        let popup = iced::window::Id::unique();
        a.popup = Some(popup);
        for left in [true, false] {
            a.popup_anchor.1 = left;
            send(a, key(Named::Home));
            send(a, key(Named::Tab));
            assert_eq!(a.tray_focus, Some(1));
            send(
                a,
                key(if left {
                    Named::ArrowRight
                } else {
                    Named::ArrowDown
                }),
            );
            assert_eq!(a.tray_focus, Some(0));
            send(a, key(Named::ArrowUp));
            assert_eq!(a.tray_focus, Some(2));
            send(a, key(Named::ArrowDown));
            assert_eq!(a.tray_focus, Some(0));
            send(a, key(Named::ArrowLeft));
            assert_eq!(a.tray_focus, Some(1));
            send(a, key(Named::Enter));
            assert!(a.mute_menu);
            assert_eq!(a.popup, Some(popup));
            let _ = a.view(popup);
            send(a, key(Named::Escape));
            assert!(!a.mute_menu);
            assert_eq!(a.popup, Some(popup));
        }
        send(a, key(Named::Escape));
        assert!(a.popup.is_none());
    });
}
#[test]
fn covered_reaction_does_not_appear_on_the_foreground_card() {
    with_app(|app| {
        app.grid.blocks.truncate(2);
        for (i, block) in app.grid.blocks.iter_mut().enumerate() {
            block.start = app.grid.week + i as i64 * 15;
            block.end = block.start + 405;
            block.profile.note = None;
            block.profile.reaction = (i == 0).then(|| "😊".into());
        }
        let layers = |app: &App| {
            let view = app.surface(iced::Size::new(1152., 720.));
            iced_core::widget::Tree::new(&view).children.len()
        };
        assert_eq!(layers(app), 1);
        app.grid.blocks[1].profile.reaction = Some("😊".into());
        assert_eq!(layers(app), 2);
    });
}
#[test]
fn moving_and_resizing_keep_note_and_reaction_layers() {
    use dawkly_core::calendar::{Transfer, DAY};
    use timetable::DropPlan;
    with_app(|app| {
        app.grid.blocks.truncate(1);
        let b = &mut app.grid.blocks[0];
        b.start = app.grid.week + 480;
        b.end = b.start + 180;
        b.profile.note = Some("Bring notes".into());
        b.profile.reaction = Some("😊".into());
        let b = b.clone();
        {
            use iced::{Color, Font, Pixels, Size};
            use iced_core::renderer::Headless;
            let size = Size::new(1152., 720.);
            let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
            let mut ui = iced_runtime::UserInterface::build(
                app.timetable(size),
                size,
                Default::default(),
                &mut renderer,
            );
            let theme = crate::style::theme(true);
            ui.draw(
                &mut renderer,
                &theme,
                &iced_core::renderer::Style {
                    text_color: theme.palette().text,
                },
                iced::mouse::Cursor::Unavailable,
            );
            let image = renderer.screenshot(Size::new(1440, 900), 1.25, Color::BLACK);
            let ys: Vec<_> = (360..430)
                .filter(|y| {
                    (85..300).any(|x| {
                        let px = &image[(y * 1440 + x) * 4..][..3];
                        px[0] > 200 && px[1] > 100 && px[2] < 100
                    })
                })
                .collect();
            // The 11:00 edge is at 412.5 physical pixels at 125% DPI.
            assert!(ys.last().is_some_and(|y| (404..=409).contains(y)), "{ys:?}");
        }
        let layers = |app: &App| {
            let view = app.surface(iced::Size::new(1152., 720.));
            iced_core::widget::Tree::new(&view).children.len()
        };
        // One canvas plus the reaction per visible card (stationary compact notes paint on canvas).
        let per_card = 1;
        assert_eq!(layers(app), 1 + per_card);
        for shift in [0, 15, DAY, 6 * DAY] {
            app.grid.drag_preview(Some(DropPlan::Transfer(
                Transfer::Move,
                vec![b.clone().shifted(shift)],
            )));
            assert_eq!(layers(app), 1 + per_card, "move {shift}");
        }
        app.grid
            .drag_preview(Some(DropPlan::Resize(0, b.start, b.end + 30)));
        assert_eq!(layers(app), 1 + per_card);
        app.grid.drag_preview(Some(DropPlan::Transfer(
            Transfer::Copy,
            vec![b.shifted(DAY)],
        )));
        assert_eq!(layers(app), 1 + 2 * per_card);
    });
}

#[test]
fn tray_keeps_quit_visible_with_or_without_status() {
    use iced::{Color, Pixels, Size};
    use iced_core::renderer::Headless;
    with_app(|a| {
        let popup = window::Id::unique();
        a.popup = Some(popup);
        a.grid.now = a
            .session
            .data
            .schedule
            .blocks
            .iter()
            .map(|b| b.start)
            .min()
            .unwrap();
        let t = a.grid.now;
        let first = a.session.data.schedule.blocks[0].clone();
        a.session.data.schedule.blocks = (0..5)
            .map(|i| {
                let mut b = first.clone();
                b.id = i.to_string();
                b.color = "#e43077".into();
                b.start = if i < 2 {
                    t
                } else {
                    t + 3 * dawkly_core::calendar::DAY
                };
                b.end = b.start + 60;
                b
            })
            .collect();
        let all = a.session.data.schedule.blocks.clone();
        for (range, height) in [(0..0, 103.), (0..2, 128.), (2..5, 136.), (0..5, 161.)] {
            let has_next = range.end > 2;
            a.session.data.schedule.blocks = all[range].to_vec();
            assert_eq!(a.tray_height(), height);
            for (label, open, left) in [
                ("main", false, false),
                ("left", true, true),
                ("right", true, false),
            ] {
                a.mute_menu = open;
                a.popup_anchor.1 = left;
                let mut size = iced::Size::new(platform::TRAY_WIDTH, a.tray_height());
                if open {
                    size.width += platform::MUTE_WIDTH;
                }
                let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
                let mut ui = iced_runtime::UserInterface::build(
                    a.view(popup),
                    size,
                    Default::default(),
                    &mut renderer,
                );
                let theme = crate::style::theme(true);
                ui.draw(
                    &mut renderer,
                    &theme,
                    &iced_core::renderer::Style {
                        text_color: theme.palette().text,
                    },
                    iced::mouse::Cursor::Unavailable,
                );
                let size = Size::new(size.width as u32, size.height as u32);
                let image = renderer.screenshot(size, 1., Color::BLACK);
                let offset = if left {
                    platform::MUTE_WIDTH as usize
                } else {
                    0
                };
                // Current starts exactly at t, so only Next has an activity-colored mark.
                let mut swatch_pixels = 0;
                for pixel in image
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| (p[..3] == [0xe4, 0x30, 0x77]).then_some(i))
                {
                    let x = pixel % size.width as usize;
                    assert!(
                        x > offset + 30 && x < offset + 65,
                        "unexpected tray marker at {x}"
                    );
                    swatch_pixels += 1;
                }
                if has_next {
                    assert!(
                        (64..100).contains(&swatch_pixels),
                        "swatch pixels {swatch_pixels}"
                    );
                } else {
                    assert_eq!(swatch_pixels, 0);
                }
                let has_label = |y: usize| {
                    (offset + 11..offset + 46)
                        .any(|x| image[(y * size.width as usize + x) * 4] > 110)
                };
                let h = size.height as usize;
                if open {
                    let x = if left { 12 } else { size.width as usize - 136 };
                    for index in 0..3 {
                        let top = h - platform::tray::FLYOUT_HEIGHT as usize
                            + 4
                            + index * platform::tray::ACTION_HEIGHT as usize;
                        assert!(
                            (top..top + 29)
                                .filter(|y| (x..x + 45)
                                    .any(|xx| image[(y * size.width as usize + xx) * 4] > 110))
                                .count()
                                >= 7,
                            "missing mute option {index}, left={left}"
                        );
                    }
                }
                assert!(
                    (h - 26..h - 4).filter(|&y| has_label(y)).count() >= 7,
                    "{label}"
                );
                assert!(!(h - 3..h).any(has_label), "{label} clipped");
            }
        }
    });
}
#[test]
fn returning_to_today_does_not_flash_the_active_blocks() {
    with_app(|app| {
        let week = app.session.current_week();
        send(app, Message::Week(1));
        let _ = app.update(Message::LocateNow);
        assert!(app.grid.cue.is_some());
        let _ = app.update(Message::Week(0));
        assert_eq!(app.grid.week, week);
        assert!(app.grid.cue.is_none());
        assert!(app.grid.selected.is_empty());
    });
}

#[test]
fn panels_render_and_dismiss_in_compact_and_roomy_windows() {
    use iced::{Pixels, Size};
    use iced_core::renderer::Headless;
    with_app(|a| {
        let window = window::Id::unique();
        let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
        for panel in [
            Panel::Edit,
            Panel::Help,
            Panel::Menu,
            Panel::MenuDescription,
            Panel::Slot,
            Panel::Transfer,
            Panel::More,
            Panel::Export,
            Panel::Suggestions,
            Panel::Emoji,
            Panel::Reset,
            Panel::Create,
            Panel::Details,
            Panel::Time,
            Panel::Color,
            Panel::Alerts,
            Panel::Repeat,
            Panel::Stats,
            Panel::Settings,
            Panel::CopyWeek,
            Panel::Note,
            Panel::Activity,
            Panel::Remove,
            Panel::Import,
            Panel::Restore,
        ] {
            send(a, key(Named::Home));
            let range = (a.grid.week + 60, a.grid.week + 120);
            match panel {
                Panel::Activity => send(a, Message::Activity(None)),
                Panel::Remove => send(
                    a,
                    Message::Remove(a.session.data.schedule.activities[0].id.clone()),
                ),
                Panel::Note => send(a, Message::Key(Key::Character("n".into()), Modifiers::CTRL)),
                _ => {
                    let task = a.open_editor(panel, Some(range));
                    drain(a, task);
                }
            }
            if panel == Panel::Restore {
                let snapshot = Archive::snapshot(&a.session.store.lock().unwrap()).unwrap();
                a.archive = Some(("Test backup".to_owned(), Arc::new(snapshot)));
            }
            if panel == Panel::Import {
                a.import = Some(Arc::new(dawkly_core::range::ImportPlan {
                    schedule: a.session.data.schedule.clone(),
                    added: 0,
                    skipped: 1,
                }));
            }
            assert_eq!(a.editor.as_ref().unwrap().panel, panel);
            for (width, height, dark) in [(640., 460., true), (1152., 791., false)] {
                let mut ui = iced_runtime::UserInterface::build(
                    if matches!(panel, Panel::Settings | Panel::Note) {
                        a.view(window)
                    } else {
                        a.panel(a.editor.as_ref().unwrap())
                    },
                    Size::new(width, height),
                    Default::default(),
                    &mut renderer,
                );
                // Widgets default to disabled until their first redraw event.
                let _ = ui.update(
                    &[iced::Event::Window(iced::window::Event::RedrawRequested(
                        std::time::Instant::now(),
                    ))],
                    iced::mouse::Cursor::Unavailable,
                    &mut renderer,
                    &mut iced_core::clipboard::Null,
                    &mut Vec::new(),
                );
                let theme = crate::style::theme(dark);
                ui.draw(
                    &mut renderer,
                    &theme,
                    &iced_core::renderer::Style {
                        text_color: theme.palette().text,
                    },
                    iced::mouse::Cursor::Unavailable,
                );
                let image = renderer.screenshot(
                    Size::new(width as u32, height as u32),
                    1.,
                    iced::Color::BLACK,
                );
                // Check the actual panel background, independent of installed fonts.
                let (pixels, _) = image.as_chunks::<4>();
                let colors = crate::style::palette(&theme);
                let surface = if panel == Panel::Note {
                    colors.timetable
                } else if panel == Panel::Settings {
                    colors.canvas
                } else {
                    colors.surface
                }
                .into_rgba8();
                assert!(
                    pixels.iter().filter(|p| **p == surface).take(100).count() == 100,
                    "{panel:?} {width}"
                );
                if matches!(
                    panel,
                    Panel::Activity | Panel::Time | Panel::Color | Panel::Alerts | Panel::Details
                ) {
                    // The primary action must fit before any scrolling, even at minimum height.
                    let accent = crate::style::palette(&theme).accent.into_rgba8();
                    let rows = pixels
                        .chunks_exact(width as usize)
                        .filter(|line| line.iter().filter(|p| **p == accent).take(20).count() == 20)
                        .count();
                    assert!(
                        rows >= 32,
                        "{panel:?} at {width} has only {rows} visible action rows"
                    );
                }
                if panel == Panel::Help {
                    // The full set of shortcuts fits on desktop. At minimum height
                    // it must scroll without painting a thick accent stripe.
                    let w = width as usize;
                    // The thumb is a continuous strip. Its x position follows the content width.
                    let fg = crate::style::palette(&theme).text.into_rgba8();
                    let thumb = (0..w)
                        .filter(|&x| {
                            (100..120).all(|y| {
                                let p = pixels[y * w + x];
                                (0..3).all(|i| {
                                    p[i].abs_diff(
                                        (surface[i] as f32 * 0.73 + fg[i] as f32 * 0.27).round()
                                            as u8,
                                    ) <= 2
                                })
                            })
                        })
                        .count();
                    assert_eq!(thumb, if width < 800. { 4 } else { 0 }, "{width}");
                }
            }
            send(a, key(Named::Escape));
            assert!(
                a.editor.as_ref().is_none_or(|e| e.panel != panel),
                "{panel:?}"
            );
            a.cancel();
            a.import = None;
        }
    });
}

#[test]
fn stationary_pointer_keeps_wrapped_and_empty_notes_stable() {
    use iced::{mouse, Event, Pixels, Point, Size};
    with_app(|app| {
        app.grid.notes = true;
        app.grid.blocks.truncate(1);
        let block = &mut app.grid.blocks[0];
        block.start = app.grid.week + 480;
        block.end = block.start + 180;
        block.profile.note = Some("stgtsgntgntgstgntgng".into());
        let mut empty = block.shifted(dawkly_core::calendar::DAY);
        empty.id = "empty".into();
        empty.profile.note = None;
        app.grid.blocks.push(empty);
        let size = Size::new(1152., 720.);
        let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
        let mut cache = iced_runtime::user_interface::Cache::default();
        let mut frame = |app: &mut App, position: Point, event: Event| {
            let mut ui = iced_runtime::UserInterface::build(
                app.timetable(size),
                size,
                std::mem::take(&mut cache),
                &mut renderer,
            );
            let mut messages = Vec::new();
            let _ = ui.update(
                &[event],
                mouse::Cursor::Available(position),
                &mut renderer,
                &mut iced_core::clipboard::Null,
                &mut messages,
            );
            cache = ui.into_cache();
            for msg in messages {
                send(app, msg);
            }
        };
        // First day, 08:00. Find the bottom of the actual compact hit area
        // independently of font shaping and the available space beside the title.
        let point = (242..310)
            .rev()
            .map(|y| Point::new(182., y as f32))
            .find(|&position| {
                frame(
                    app,
                    position,
                    Event::Mouse(mouse::Event::CursorMoved { position }),
                );
                app.grid.corner.is_some()
            })
            .expect("pointer entered compact note");
        let corner = app.grid.corner;
        for _ in 0..8 {
            frame(
                app,
                point,
                Event::Window(window::Event::RedrawRequested(iced::time::Instant::now())),
            );
            assert_eq!(app.grid.corner, corner, "lost hover at {point:?}");
        }
        // Move directly to the next card. Once the empty bubble appears,
        // the stack masks the canvas cursor underneath it on every move.
        let second = timetable::Corner(1, app.grid.week + dawkly_core::calendar::DAY);
        for x in [310., 345., 346., 345., 346.] {
            let position = Point::new(x, 250.);
            frame(
                app,
                position,
                Event::Mouse(mouse::Event::CursorMoved { position }),
            );
            for _ in 0..3 {
                frame(
                    app,
                    position,
                    Event::Window(window::Event::RedrawRequested(iced::time::Instant::now())),
                );
                assert_eq!(app.grid.hot, Some(second));
                assert_eq!(app.grid.corner, (x > 340.).then_some(second));
            }
        }
        let position = Point::new(440., 250.);
        frame(
            app,
            position,
            Event::Mouse(mouse::Event::CursorMoved { position }),
        );
        assert!(app.grid.corner.is_none());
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
fn keyboard_actions_follow_custom_menu_and_return_to_grid() {
    with_app(|a| {
        a.session.data.preferences["hiddenBlockActions"] = serde_json::json!(["time"]);
        send(a, key(Named::Home));
        send(a, key(Named::ContextMenu));
        send(a, key(Named::End));
        let id = window::Id::unique();
        assert!(a.title(id).ends_with("More actions"));
        assert!(matches!(
            a.block_shortcut("t"),
            Some(Message::Panel(Panel::Time))
        ));
        assert!(matches!(a.block_shortcut("D"), Some(Message::Duplicate)));
        send(a, key(Named::Enter));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::More);
        send(a, key(Named::Tab));
        assert!(a.title(id).ends_with("Edit time"));
        send(a, key(Named::Enter));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Time);
        send(a, key(Named::Escape));
        assert_eq!(a.grid.selected, [0]);
        send(a, key(Named::ContextMenu));
        send(a, key(Named::ArrowRight));
        send(a, key(Named::Enter));
        assert!(a.grid.blocks[0].profile.reaction.is_some());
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
fn captured_escape_dismisses_a_field_but_preserves_restored_selection() {
    with_app(|a| {
        send(a, key(Named::Home));
        send(a, key(Named::F2));
        send(a, Message::CapturedEscape);
        assert!(a.editor.is_none());
        send(a, Message::BeginGesture);
        send(a, Message::AbortGesture);
        send(a, Message::CapturedEscape);
        assert_eq!(a.grid.selected, [0]);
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

#[test]
fn more_actions_hover_cancels_stale_transitions_and_preserves_parent() {
    use crate::editor::MoreTarget::{Submenu, Trigger};
    with_app(|a| {
        a.session.data.preferences["hiddenBlockActions"] = serde_json::json!(["time"]);
        send(a, Message::Context(0));
        let anchor = a.editor.as_ref().unwrap().anchor;
        // Deliver timer completions explicitly, including those already cancelled.
        let hover = |a: &mut App, inside| {
            let _ = a.update(Message::MoreHover(Trigger, inside));
            Message::MoreDelay(a.editor.as_ref().unwrap().more_delay.unwrap(), inside)
        };
        let pending = hover(a, true);
        send(a, Message::MoreHover(Trigger, false));
        send(a, pending);
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Menu);
        let open = hover(a, true);
        send(a, open);
        let closing = hover(a, false);
        send(a, Message::MoreHover(Submenu, true));
        send(a, Message::MoreHover(Trigger, false));
        send(a, closing);
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::More);
        let _ = a.update(Message::MoreHover(Submenu, false));
        let token = a.editor.as_ref().unwrap().more_delay.unwrap();
        send(a, Message::MoreDelay(token, false));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Menu);
        send(a, key(Named::End));
        send(a, key(Named::ArrowRight));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::More);
        send(a, key(Named::ArrowLeft));
        assert_eq!(a.editor.as_ref().unwrap().anchor, anchor);
        send(a, key(Named::Enter));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::More);
        send(a, key(Named::Escape));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Menu);
        send(a, key(Named::Escape));
        assert!(a.editor.is_none());
    });
}

#[test]
fn menu_keyboard_reaches_bare_links_after_the_preview_cutoff() {
    with_app(|a| {
        a.session.data.preferences["descriptionDisplay"] = serde_json::json!("menu");
        a.grid.blocks[0].profile.description =
            Some("one.com\n2\n3\n4\n5\nwww.example.org/x".into());
        send(a, Message::Context(0));
        for expected in ["https://one.com/", "https://www.example.org/x"] {
            send(a, key(Named::Tab));
            let i = a.editor.as_ref().unwrap().menu_focus.unwrap();
            assert!(
                matches!(&a.menu_targets(Panel::Menu)[i].2, Message::Link(url) if url.as_str()==expected)
            );
        }
        send(a, key(Named::ArrowDown));
        assert!(matches!(
            a.menu_targets(Panel::Menu)[2].2,
            Message::Panel(Panel::Details)
        ));
        a.session.data.preferences["descriptionDisplay"] = serde_json::json!("none");
        assert!(matches!(
            a.menu_targets(Panel::Menu)[0].2,
            Message::Panel(Panel::Details)
        ));
        assert!(
            matches!(a.block_shortcut("l"),Some(Message::Link(url)) if url.as_str()=="https://one.com/")
        );
    });
}

mod error_recovery_and_restore;
mod frame_tray_and_planning;
mod picker_clipboard_and_editors;
