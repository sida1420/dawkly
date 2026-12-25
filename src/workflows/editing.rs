use super::*;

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
fn clock_hour_click_updates_time_immediately_and_picker_uses_create_new_block_label() {
    use dawkly_core::activity::Choice;
    use editor::datetime::{Input, Picker, Target};
    let (label, _) = editor::picker::options(Choice::OneOff("Dentist".into()));
    assert_eq!(label, "Create new block “Dentist”");
    with_app(|a| {
        send(a, key(Named::Home));
        send(a, key(Named::F2));
        send(
            a,
            Message::Picker(Input::Show(Picker::Clock(Target::Start, 510))),
        );
        send(
            a,
            Message::Picker(Input::Select(Picker::Clock(Target::Start, 630))),
        );
        assert_eq!(a.editor.as_ref().map(|e| e.start.as_str()), Some("10:30"));
        assert!(a.editor.as_ref().is_some_and(|e| e.picker.is_some()));
        send(a, Message::Picker(Input::Confirm));
        assert!(a.editor.as_ref().is_some_and(|e| e.picker.is_none()));
        assert_eq!(a.editor.as_ref().map(|e| e.start.as_str()), Some("10:30"));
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
        // Base canvas + clock layer (2) when covered, plus 1 reaction layer when foreground card has one.
        assert_eq!(layers(app), 2);
        app.grid.blocks[1].profile.reaction = Some("😊".into());
        assert_eq!(layers(app), 3);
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
        // Base canvas + clock layer (2) plus the reaction per visible card (stationary compact notes paint on canvas).
        let per_card = 1;
        assert_eq!(layers(app), 2 + per_card);
        for shift in [0, 15, DAY, 6 * DAY] {
            app.grid.drag_preview(Some(DropPlan::Transfer(
                Transfer::Move,
                vec![b.clone().shifted(shift)],
            )));
            assert_eq!(layers(app), 2 + per_card, "move {shift}");
        }
        app.grid
            .drag_preview(Some(DropPlan::Resize(0, b.start, b.end + 30)));
        assert_eq!(layers(app), 2 + per_card);
        app.grid.drag_preview(Some(DropPlan::Transfer(
            Transfer::Copy,
            vec![b.shifted(DAY)],
        )));
        assert_eq!(layers(app), 2 + 2 * per_card);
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
fn more_actions_hover_cancels_stale_transitions_and_preserves_parent() {
    use crate::editor::MoreTarget::{Submenu, Trigger};
    with_app(|a| {
        a.session.data.preferences["hiddenBlockActions"] = serde_json::json!(["time"]);
        send(a, Message::Context(0));
        let anchor = a.editor.as_ref().unwrap().anchor;
        // Deliver timer completions explicitly, including those already cancelled.
        let hover = |a: &mut App, inside| {
            drop(a.update(Message::MoreHover(Trigger, inside)));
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
        drop(a.update(Message::MoreHover(Submenu, false)));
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
