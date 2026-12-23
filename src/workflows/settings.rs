use super::*;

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
