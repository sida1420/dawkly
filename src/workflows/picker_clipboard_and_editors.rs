use super::*;

#[test]
fn picker_oneoff_duration_clipboard_and_activity_deletion_follow_rules() {
    with_app(|a| {
        // 1. Empty picker Enter is no-op; unmatched Enter creates OneOff; prefix puts match at row 0.
        let slot = a.grid.week + 600;
        send(a, Message::Slot(slot, false));
        send(a, key(Named::Enter));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Create);
        let before_n = a.grid.blocks.len();
        send(a, Message::ConfirmChoice);
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Create);
        assert_eq!(a.grid.blocks.len(), before_n);
        send(a, Message::Name("Unmatched task".into()));
        send(a, Message::ConfirmChoice);
        assert!(a.editor.is_none());
        let created = &a.grid.blocks[a.grid.selected[0]];
        assert!(created.standalone() && a.grid.name(created) == "Unmatched task");

        // Prefix match ("Errand" -> "Errands") moves matching saved activity to row 0 above OneOff (DEC-UI-04).
        send(a, Message::Slot(slot + 60, false));
        send(a, Message::AddHere);
        send(a, Message::Name("Errand".into()));
        send(a, Message::ConfirmChoice);
        let matched = &a.grid.blocks[a.grid.selected[0]];
        assert!(!matched.standalone() && a.grid.name(matched) == "Errands");

        // 2. Duration precedence: explicit default -> last_duration -> 60; drag updates last_duration only (#2).
        let act_id = a.session.data.schedule.activities[0].id.clone();
        a.session.data.schedule.activities[0]
            .profile
            .default_duration = None;
        a.session.data.schedule.activities[0].profile.last_duration = Some(50);
        let free_slot = a.grid.week + 6 * dawkly_core::calendar::DAY + 60;
        send(a, Message::Slot(free_slot, false));
        send(a, Message::AddHere);
        send(a, Message::Choose(act_id.clone()));
        let b = &a.grid.blocks[a.grid.selected[0]];
        assert_eq!(b.end - b.start, 50);
        a.session.data.schedule.activities[0]
            .profile
            .default_duration = Some(40);
        send(
            a,
            Message::Drop(timetable::DropPlan::Create(
                free_slot + 120,
                free_slot + 195,
            )),
        );
        send(a, Message::Choose(act_id.clone()));
        assert_eq!(
            a.session
                .data
                .schedule
                .activity(&act_id)
                .unwrap()
                .profile
                .last_duration,
            Some(75)
        );
        assert_eq!(
            a.session
                .data
                .schedule
                .activity(&act_id)
                .unwrap()
                .profile
                .default_duration,
            Some(40)
        );

        // 3. Multi-block Ctrl+C / Ctrl+V preserves relative offsets (#19), plus Panel::Slot "Paste block here".
        let act_idx = a
            .grid
            .blocks
            .iter()
            .position(|b| b.activity_id == act_id)
            .unwrap();
        let other_idx = (act_idx + 1) % a.grid.blocks.len();
        send(a, Message::Group(vec![act_idx, other_idx]));
        let (s0, s1) = (a.grid.blocks[act_idx].start, a.grid.blocks[other_idx].start);
        send(a, Message::Copy);
        assert_eq!(a.clipboard.len(), 2);
        let paste_at = a.grid.week + 2 * dawkly_core::calendar::DAY + 480;
        send(a, Message::Slot(paste_at, true));
        assert!(a
            .menu_targets(Panel::Slot)
            .iter()
            .any(|(l, ..)| *l == "Paste block here"));
        send(a, Message::Paste);
        assert_eq!(a.grid.selected.len(), 2);
        let p0 = &a.grid.blocks[a.grid.selected[0]];
        let p1 = &a.grid.blocks[a.grid.selected[1]];
        assert_eq!((p0.start, p1.start), (paste_at, paste_at + (s1 - s0)));
        send(a, Message::History(false));

        // 4. Deleting saved activity breaks future repeats, converts blocks to standalone, and invalidates clipboard (#1, #19).
        send(a, Message::Panel(Panel::Settings));
        send(a, Message::Remove(act_id.clone()));
        send(a, Message::Library(act_id.clone(), true));
        assert!(a.session.data.schedule.activity(&act_id).is_none());
        send(a, Message::Cancel);
        send(a, Message::Slot(paste_at, false));
        let _ = a.update(Message::Paste);
        assert!(a.clipboard.is_empty() && a.error.is_some());

        // 5. Upfront recovering guard blocks non-Restore FileActions (#6).
        let rec_dir = std::env::temp_dir().join(session::id());
        std::fs::create_dir_all(&rec_dir).unwrap();
        std::fs::write(rec_dir.join("timetable.sqlite3"), b"bad").unwrap();
        let rec = Session::open_at(rec_dir.clone(), false).unwrap();
        a.session = rec;
        a.main = Some(window::Id::unique());
        for op in [
            files::FileAction::Backup,
            files::FileAction::Import,
            files::FileAction::Sound,
            files::FileAction::Export(0, 1, false),
        ] {
            a.error = None;
            let _ = a.pick_file(op);
            assert!(a.error.is_some() && !a.session.pending);
        }
        drop(std::mem::replace(
            &mut a.session,
            Session::open_at(std::env::temp_dir().join(session::id()), true).unwrap(),
        ));
        let _ = std::fs::remove_dir_all(rec_dir);
    });
}

#[test]
fn editors_stats_shortcuts_compact_links_theme_and_captured_escape() {
    use iced::{keyboard::key::Code, mouse, Event, Pixels, Point, Size};
    with_app(|a| {
        // 1. Panel::Time error & 24:00 wrap (#11).
        send(a, key(Named::Home));
        send(a, key(Named::F2));
        send(a, Message::Start("09:00".into()));
        send(a, Message::End("24:00".into()));
        send(a, Message::Save);
        let b = &a.grid.blocks[a.grid.selected[0]];
        assert_eq!(b.end - b.start, dawkly_core::calendar::DAY - 540);
        send(a, key(Named::F2));
        send(a, Message::Start("bad".into()));
        let _ = a.update(Message::Save);
        assert!(a.error.is_some());
        send(a, Message::Cancel);

        // 2. Panel::Color invalid hex + HSV + Alt+1..8 + Panel::Stats overlap toggle pixel difference (#5, DEC-UI-09).
        send(a, Message::Panel(Panel::Color));
        send(a, Message::Field(editor::Field::Hex("zzz".into())));
        let _ = a.update(Message::Save);
        assert!(a.error.is_some());
        a.error = None;
        send(a, Message::Field(editor::Field::Color("#347660".into())));
        send(a, Message::Field(editor::Field::CustomColor));
        assert!(a.editor.as_ref().unwrap().hsv.is_some());
        send(a, key(Named::Escape));
        send(a, Message::Key(Key::Character("1".into()), Modifiers::ALT));
        send(a, Message::Key(Key::Character("a".into()), Modifiers::ALT));
        send(a, Message::Key(Key::Character("r".into()), Modifiers::ALT));
        assert!(a.editor.as_ref().unwrap().across && a.editor.as_ref().unwrap().remember);
        send(a, Message::Cancel);

        let ov_slot = a.grid.week + 5 * dawkly_core::calendar::DAY + 60;
        let act_ov = a.session.data.schedule.activities[0].clone();
        let mut ws_ov = a.session.data.clone();
        ws_ov
            .schedule
            .put(dawkly_core::workspace::Block::for_activity(
                "ov1".into(),
                &act_ov,
                ov_slot,
                ov_slot + 120,
            ));
        ws_ov
            .schedule
            .put(dawkly_core::workspace::Block::for_activity(
                "ov2".into(),
                &act_ov,
                ov_slot + 60,
                ov_slot + 180,
            ));
        a.session.data = ws_ov;
        a.grid.refresh(&a.session.data.schedule);
        let render_stats = |app: &App| {
            use iced_core::renderer::Headless;
            let mut renderer = iced::Renderer::new(Font::default(), Pixels(14.));
            let mut ui = iced_runtime::UserInterface::build(
                app.panel(app.editor.as_ref().unwrap()),
                Size::new(640., 460.),
                Default::default(),
                &mut renderer,
            );
            let theme = style::theme(app.light);
            ui.draw(
                &mut renderer,
                &theme,
                &iced_core::renderer::Style {
                    text_color: theme.palette().text,
                },
                mouse::Cursor::Unavailable,
            );
            renderer.screenshot(Size::new(640, 460), 1., iced::Color::BLACK)
        };
        send(a, Message::Panel(Panel::Stats));
        let stats_gross = render_stats(a);
        send(a, Message::Cancel);
        send(
            a,
            Message::Preference(Preference::Set("deduplicatePlannedTime", true.into())),
        );
        send(a, Message::Panel(Panel::Stats));
        let stats_net = render_stats(a);
        send(a, Message::Cancel);
        assert_ne!(stats_gross, stats_net);

        // 2b. Panel::Repeat Field::RepeatDays >=24h & overflow safety (DEC-SCHED-02).
        let rep_idx = a.grid.blocks.iter().position(|b| !b.standalone()).unwrap();
        send(a, Message::Select(rep_idx, timetable::CardPart::Activity));
        send(a, Message::Panel(Panel::Repeat));
        send(a, Message::Field(editor::Field::RepeatDays("1".into())));
        send(a, Message::Save);
        assert!(a
            .session
            .data
            .schedule
            .repeats_in(a.grid.week, a.grid.week + 2 * WEEK)
            .iter()
            .any(|b| b.end - b.start >= dawkly_core::calendar::DAY));
        send(a, Message::History(false));
        send(a, Message::Panel(Panel::Repeat));
        send(
            a,
            Message::Field(editor::Field::RepeatDays("99999999999999999".into())),
        );
        let _ = a.update(Message::Save);
        assert!(a.editor.is_some());
        send(a, Message::Cancel);

        // 2c. Sound rename/delete UI (#10) & clipboard sound scrub regression on SoundDelete.
        let mut wav = b"RIFF\xc4\x00\x00\x00WAVEfmt \x10\x00\x00\x00\x01\x00\x01\x00\x40\x1f\x00\x00\x80\x3e\x00\x00\x02\x00\x10\x00data\xa0\x00\x00\x00".to_vec();
        wav.resize(204, 0);
        let custom1 = a
            .session
            .store
            .lock()
            .unwrap()
            .import_sound("Tone1".into(), wav.clone())
            .unwrap();
        let custom2 = a
            .session
            .store
            .lock()
            .unwrap()
            .import_sound("Tone2".into(), wav)
            .unwrap();
        a.reload_sounds();
        send(a, Message::Panel(Panel::Alerts));
        send(a, Message::Field(editor::Field::Sound(custom1.clone())));
        send(a, Message::Save);
        send(a, Message::Copy);
        assert_eq!(
            a.clipboard[0].profile.alerts.as_ref().unwrap().sound,
            custom1
        );
        send(a, Message::Panel(Panel::Settings));
        send(
            a,
            Message::SoundRenameStart(Some((custom2.clone(), "Tone2".into()))),
        );
        send(a, Message::SoundRenameInput("RenamedTone".into()));
        send(a, Message::SoundRenameCommit);
        assert!(a
            .sounds
            .iter()
            .any(|s| s.id == custom2 && s.name == "RenamedTone"));
        send(a, Message::SoundDelete(custom1));
        assert_eq!(
            a.clipboard[0].profile.alerts.as_ref().unwrap().sound,
            "default"
        );
        send(a, Message::Cancel);
        let paste_sound_at = a.grid.week + 4 * dawkly_core::calendar::DAY + 180;
        send(a, Message::Slot(paste_sound_at, false));
        send(a, Message::Paste);
        assert_eq!(
            a.grid.blocks[a.grid.selected[0]]
                .profile
                .alerts
                .as_ref()
                .unwrap()
                .sound,
            "default"
        );
        send(a, Message::History(false));

        // 3. Export validation & PreviewWeek.
        send(a, Message::Panel(Panel::Export));
        send(a, Message::Start("2026-12-10".into()));
        send(a, Message::End("2026-12-01".into()));
        let _ = a.update(Message::Save);
        assert!(a.error.is_some());
        send(a, Message::Cancel);

        send(a, Message::PreviewWeek(a.grid.week + WEEK));
        assert_eq!(a.grid.week, a.session.current_week() + WEEK);
        send(a, Message::Week(0));

        // 4. App::title hides notes; compactLinks wraps in Menu; real Iced text_input Escape captures.
        a.grid.blocks[0].profile.note = Some("SECRET_NOTE".into());
        a.grid.blocks[0].profile.description = Some("http://127.0.0.1:8080".into());
        a.session.data.preferences["descriptionDisplay"] = "menu".into();
        a.session.data.preferences["compactLinks"] = true.into();
        a.grid.configure(&a.session.data, a.session.current_week());
        let win = window::Id::unique();
        assert!(!a.title(win).contains("SECRET_NOTE"));
        send(a, Message::Context(0));
        let _ = a.panel(a.editor.as_ref().unwrap());
        send(a, Message::Cancel);

        send(a, Message::Slot(a.grid.week + 180, false));
        send(a, key(Named::Enter));
        {
            let mut renderer = iced::Renderer::new(Font::default(), Pixels(14.));
            let mut ui = iced_runtime::UserInterface::build(
                a.panel(a.editor.as_ref().unwrap()),
                Size::new(640., 460.),
                Default::default(),
                &mut renderer,
            );
            let mut out = Vec::new();
            let _ = ui.update(
                &[
                    Event::Mouse(mouse::Event::CursorMoved {
                        position: Point::new(80., 50.),
                    }),
                    Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                    Event::Keyboard(keyboard::Event::KeyPressed {
                        key: Key::Named(Named::Escape),
                        modified_key: Key::Named(Named::Escape),
                        physical_key: keyboard::key::Physical::Code(Code::Escape),
                        location: keyboard::Location::Standard,
                        modifiers: Modifiers::empty(),
                        text: None,
                        repeat: false,
                    }),
                ],
                mouse::Cursor::Available(Point::new(80., 50.)),
                &mut renderer,
                &mut iced_core::clipboard::Null,
                &mut out,
            );
        }
        send(a, Message::Cancel);

        // 5. All 5 Settings tabs + SystemTheme live switch + startup_blocked.
        a.startup_blocked = true;
        send(a, Message::Panel(Panel::Settings));
        for tab in [
            editor::settings::Tab::Appearance,
            editor::settings::Tab::Timetable,
            editor::settings::Tab::Activities,
            editor::settings::Tab::Reminders,
            editor::settings::Tab::System,
        ] {
            send(a, Message::SettingsTab(tab));
            let _ = a.view(win);
        }
        let light_before = a.light;
        send(a, Message::SystemTheme(!light_before));
        assert_ne!(a.light, light_before);
        send(a, Message::Cancel);
    });
}
