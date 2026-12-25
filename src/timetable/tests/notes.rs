use super::*;

#[test]
fn countdown_is_only_for_the_next_start_today() {
    let mut schedule = Schedule::default();
    for start in [420, 540, 610, DAY + 120] {
        schedule.put(serde_json::from_value(serde_json::json!({"id":start.to_string(),"activityId":"a","color":"#777777","start":start,"end":start+60})).unwrap());
    }
    let mut grid = Grid::new(&schedule, 0, 460, 15);
    assert!(grid.next_today(540));
    assert!(!grid.next_today(610));
    grid.now = 540;
    assert!(!grid.next_today(540));
    assert!(grid.next_today(610));
    grid.now = 650;
    assert!(!grid.next_today(DAY + 120));
}

#[test]
fn compact_note_hit_regions_exclude_foreground_cards() {
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let start = app.grid.week + 13 * 60 + 30;
        for gap in 15..=90 {
            let mut s = Schedule::default();
            let mut back = Block::titled(
                "back".into(),
                "drsrd".into(),
                "#347660".into(),
                start,
                start + 285,
            );
            back.profile.note = Some("sdrsrrsddddddddddddr".into());
            s.put(back);
            s.put(Block::titled(
                "front".into(),
                "drsrd".into(),
                "#347660".into(),
                start + gap,
                start + gap + 285,
            ));
            app.grid.refresh(&s);
            for size in [
                Size::new(1512., 912.),
                Size::new(1152., 720.),
                Size::new(720., 460.),
            ] {
                let _ = app.surface(size);
                let boxes = app.grid.layout.get(&app.grid, size);
                let hits = app.grid.note_hits.borrow();
                assert!(!hits.is_empty());
                let front = boxes.iter().find(|b| b.0 == 1).unwrap().1;
                for (_, note) in hits.iter() {
                    assert!(
                        !note.intersects(&front),
                        "gap={gap} {size:?} {note:?} covers {front:?}"
                    );
                }
                if size.width > 1500. && gap == 42 {
                    assert!(
                        hits.iter()
                            .any(|(_, p)| p.x + p.width > front.x + front.width - 5.
                                && p.height > 18.)
                    );
                }
            }
        }
    });
}

#[test]
fn live_overlap_keeps_the_stationary_note_until_release() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let start = app.grid.week + 510;
        let mut schedule = Schedule::default();
        let mut back = Block::titled(
            "back".into(),
            "Deep study".into(),
            "#347660".into(),
            start,
            start + 120,
        );
        back.profile.note = Some("sdrsrrsdddddr".into());
        schedule.put(back);
        let front = Block::titled(
            "front".into(),
            "Deep study".into(),
            "#347660".into(),
            start + 180,
            start + 300,
        );
        schedule.put(front.clone());
        let size = Size::new(1152., 720.);
        let layers = |app: &crate::App| {
            let view = app.surface(size);
            iced_core::widget::Tree::new(&view).children.len()
        };
        let has_note_pixels = |app: &crate::App| {
            let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
            let mut ui = iced_runtime::UserInterface::build(
                app.surface(size),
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
                mouse::Cursor::Unavailable,
            );
            let image = renderer.screenshot(Size::new(1152, 720), 1., Color::BLACK);
            // Look for bright compact note tint pixels in column 0 around 08:30 (y ~ 255..280).
            (250..290).any(|y| {
                (70..220).any(|x| {
                    let px = &image[(y * 1152 + x) * 4..][..3];
                    px[0] > 180 && px[1] > 190 && px[2] > 180
                })
            })
        };
        for gap in [15, 45, 90] {
            app.grid.refresh(&schedule);
            let moved = front.shifted(gap - 180);
            for plan in [
                DropPlan::Transfer(Transfer::Move, vec![moved.clone()]),
                DropPlan::Transfer(Transfer::Copy, vec![moved.clone()]),
                DropPlan::Resize(1, start + gap, front.end),
            ] {
                app.grid.drag_preview(Some(plan));
                assert!(
                    has_note_pixels(app),
                    "stationary note missing during drag at {gap}"
                );
                assert!(app.grid.note_hits.borrow().is_empty());
                app.grid.drag_preview(None);
                // Base canvas + clock layer (no overlay layers while stationary note paints on canvas).
                assert_eq!(layers(app), 2);
                assert_eq!(app.grid.note_hits.borrow().len(), 1);
            }
        }
    });
}

#[test]
fn partially_covered_reaction_keeps_visible_pixels_during_move_and_release() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    crate::workflows::with_app(|app| {
        let size = Size::new(1152., 720.);
        let mut schedule = Schedule::default();
        let start = app.grid.week + 510;
        let mut back = Block::titled(
            "back".into(),
            "Study".into(),
            "#347660".into(),
            start,
            start + 120,
        );
        back.profile.reaction = Some("👍".into());
        schedule.put(back);
        let front = Block::titled(
            "front".into(),
            "Lunch".into(),
            "#347660".into(),
            start + 105,
            start + 150,
        );
        let pixels = |app: &crate::App| {
            let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
            let mut ui = iced_runtime::UserInterface::build(
                app.surface(size),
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
                mouse::Cursor::Unavailable,
            );
            let image = renderer.screenshot(Size::new(1440, 900), 1.25, Color::BLACK);
            (360..396)
                .filter(|y| {
                    (85..270).any(|x| {
                        let px = &image[(y * 1440 + x) * 4..][..3];
                        px[0] > 200 && px[1] > 100 && px[2] < 100
                    })
                })
                .collect::<Vec<usize>>()
        };
        app.grid.refresh(&schedule);
        let full = pixels(app);
        app.grid.drag_preview(Some(DropPlan::Transfer(
            Transfer::Move,
            vec![front.clone()],
        )));
        let live = pixels(app);
        assert!(
            !live.is_empty() && live.len() < full.len(),
            "{full:?} {live:?}"
        );
        assert_eq!(live.first(), full.first());
        app.grid.drag_preview(None);
        schedule.put(front);
        app.grid.refresh(&schedule);
        assert_eq!(live, pixels(app));
    });
}

#[test]
fn reaction_yields_only_to_its_own_visible_rows() {
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let mut layers = |title: &str, duration, times, width, hot| {
            let start = app.grid.week + 510;
            let mut b = Block::titled(
                "back".into(),
                title.into(),
                "#347660".into(),
                start,
                start + duration,
            );
            b.profile.reaction = Some("👍".into());
            let mut schedule = Schedule::default();
            schedule.put(b);
            app.grid.refresh(&schedule);
            app.grid.times = times;
            app.grid.hot = if hot {
                Some(Corner(0, app.grid.week))
            } else {
                None
            };
            let view = app.surface(Size::new(width, 720.));
            iced_core::widget::Tree::new(&view).children.len()
        };
        // Base canvas + clock layer (2), optional reaction, and two layers for the hovered note.
        let long = "Review project deliverables";
        assert_eq!(layers(long, 60, true, 1152., false), 2);
        assert_eq!(layers(long, 180, true, 1152., false), 3);
        assert_eq!(layers("Lab", 60, true, 1152., true), 5);
        assert_eq!(layers("Lab", 60, true, 670., true), 4);
        assert_eq!(layers("Lab", 60, false, 670., true), 5);
    });
}

#[test]
fn draft_only_covers_the_pixels_it_reaches() {
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let start = app.grid.week + 480;
        let mut s = Schedule::default();
        let mut back = Block::titled(
            "a".into(),
            "Lab".into(),
            "#347660".into(),
            start,
            start + 180,
        );
        back.profile.note = Some("Room 4".into());
        back.profile.reaction = Some("👍".into());
        s.put(back);
        app.grid.refresh(&s);
        // Base canvas + clock layer (2) plus any visible reaction/overlay layers.
        for (offset, count, note) in [(75, 3, true), (150, 4, true), (135, 2, true), (0, 3, false)]
        {
            app.grid.creation_preview(Block::titled(
                "".into(),
                "".into(),
                "#347660".into(),
                start + offset,
                start + offset + 45,
            ));
            let view = app.surface(Size::new(1152., 720.));
            assert_eq!(
                iced_core::widget::Tree::new(&view).children.len(),
                count,
                "offset={offset}"
            );
            assert_eq!(!app.grid.note_hits.borrow().is_empty(), note);
        }
    });
}

#[test]
fn hovering_empty_bubble_keeps_foreground_card_in_front() {
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let start = app.grid.week + 480;
        let mut s = Schedule::default();
        for (id, offset) in [("a", 0), ("b", 33)] {
            s.put(Block::titled(
                id.into(),
                "Lab".into(),
                "#347660".into(),
                start + offset,
                start + offset + 180,
            ));
        }
        app.grid.refresh(&s);
        let size = Size::new(1152., 720.);
        let key = Corner(0, app.grid.week);
        app.grid.hot = Some(key);
        let _ = app.surface(size);
        let before = app.grid.note_hits.borrow().clone();
        assert!(!before.is_empty());
        app.grid.corner = Some(key);
        let _ = app.surface(size);
        assert_eq!(*app.grid.note_hits.borrow(), before);
    });
}

#[test]
fn drag_duration_pixels_are_independent_of_the_note_behind_them() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let start = app.grid.week + 480;
        let size = Size::new(1152., 720.);
        let right = (app.grid.gutter() + (size.width - app.grid.gutter()) / 7. - 3.) as usize;
        let mut render = |note, drag| {
            let mut schedule = Schedule::default();
            let mut block = Block::titled(
                "a".into(),
                "Lab".into(),
                "#347660".into(),
                start,
                start + 120,
            );
            block.profile.note = note;
            schedule.put(block);
            app.grid.refresh(&schedule);
            let mut renderer = Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
            let mut ui = iced_runtime::UserInterface::build(
                app.timetable(size),
                size,
                Default::default(),
                &mut renderer,
            );
            if drag {
                for (event, y) in [
                    (mouse::Event::ButtonPressed(mouse::Button::Left), 330.),
                    (
                        mouse::Event::CursorMoved {
                            position: Point::new(100., 263.),
                        },
                        263.,
                    ),
                ] {
                    let _ = ui.update(
                        &[iced::Event::Mouse(event)],
                        mouse::Cursor::Available(Point::new(100., y)),
                        &mut renderer,
                        &mut iced_core::clipboard::Null,
                        &mut vec![],
                    );
                }
            }
            let theme = crate::style::theme(true);
            ui.draw(
                &mut renderer,
                &theme,
                &iced_core::renderer::Style {
                    text_color: theme.palette().text,
                },
                mouse::Cursor::Unavailable,
            );
            let image = renderer.screenshot(Size::new(1152, 720), 1., Color::BLACK);
            // Drag from 11:00 to 08:45. Sample inside the duration badge over the 08:00 note.
            (246..257)
                .flat_map(|y| &image[(y * 1152 + right - 42) * 4..(y * 1152 + right - 10) * 4])
                .copied()
                .collect::<Vec<_>>()
        };
        let note = Some("Meeting room".to_owned());
        assert!(render(None, false) != render(note.clone(), false));
        assert!(render(None, true) == render(note, true));
    });
}

#[test]
fn dense_noted_week_keeps_widget_tree_constant_and_renders_notes() {
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let mut schedule = Schedule::default();
        let mut idx = 0;
        for d in 0..7 {
            for row in 0..12 {
                let start = app.grid.week + d * DAY + 40 + d * 2 + row * 117;
                let mut block = Block::titled(
                    format!("b{idx}"),
                    format!("Block {idx}"),
                    "#b4632e".into(),
                    start,
                    start + 90,
                );
                block.profile.note = Some("Call".into());
                schedule.put(block);
                idx += 1;
            }
        }
        assert_eq!(schedule.blocks.len(), 84);
        app.grid.refresh(&schedule);
        let size = Size::new(1280., 720.);
        let view = app.surface(size);
        // Base canvas + clock layer (2) stays constant across a dense noted week.
        assert_eq!(iced_core::widget::Tree::new(&view).children.len(), 2);
        drop(view);
        assert_eq!(app.grid.note_hits.borrow().len(), 84);

        assert_dense_week_bubbles_rendered(app, size);
        assert_dense_week_hover_and_click(app, size);
    });
}

fn assert_dense_week_bubbles_rendered(app: &crate::App, size: Size) {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
    let mut ui = iced_runtime::UserInterface::build(
        app.surface(size),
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
        mouse::Cursor::Unavailable,
    );
    let image = renderer.screenshot(Size::new(1280, 720), 1., Color::BLACK);
    // Bright note bubble pixels should appear near the right side of columns across the week.
    let mut bright = 0;
    for y in (20..700).step_by(4) {
        for x in (80..1260).step_by(4) {
            let px = &image[(y * 1280 + x) * 4..][..3];
            if px[0] > 200 && px[1] > 190 && px[2] > 180 {
                bright += 1;
            }
        }
    }
    assert!(
        bright >= 80,
        "expected note bubbles rendered on canvas, got {bright}"
    );
}

fn assert_dense_week_hover_and_click(app: &crate::App, size: Size) {
    use iced::{widget::canvas::Program, Event};
    // Sweeping across noted cards and gaps should not publish Hover messages or rebuild surface.
    let bounds = Rectangle::with_size(size);
    let mut state = Pointer::default();
    for y in [35., 58., 80., 120.] {
        let act = app.grid.update(
            &mut state,
            &Event::Mouse(mouse::Event::CursorMoved {
                position: Point::new(100., y),
            }),
            bounds,
            mouse::Cursor::Available(Point::new(100., y)),
        );
        let msg = act.and_then(|a| a.into_inner().0);
        assert!(
            msg.is_none(),
            "expected no Message::Hover across non-empty noted card/gap at y={y}"
        );
    }

    // Hovering and clicking an actual compact note still triggers Corner hover & CornerEdit.
    let (key, hit_rect) = app.grid.note_hits.borrow()[0];
    let pt = Point::new(
        hit_rect.x + hit_rect.width * 0.5,
        hit_rect.y + hit_rect.height * 0.5,
    );
    let hover_msg = app
        .grid
        .update(
            &mut state,
            &Event::Mouse(mouse::Event::CursorMoved { position: pt }),
            bounds,
            mouse::Cursor::Available(pt),
        )
        .and_then(|a| a.into_inner().0);
    assert!(matches!(hover_msg, Some(Message::Hover(_, Some(k))) if k == key));
    assert_eq!(
        app.grid
            .mouse_interaction(&state, bounds, mouse::Cursor::Available(pt)),
        mouse::Interaction::Pointer
    );
    let press_msg = app
        .grid
        .update(
            &mut state,
            &Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(pt),
        )
        .and_then(|a| a.into_inner().0);
    assert!(matches!(press_msg, Some(Message::CornerEdit(k, false)) if k == key));
}

#[test]
fn break_preview_detaches_only_the_target_heading_even_without_ghosts() {
    crate::workflows::with_app(|a| {
        let mut b = Block::titled("a".into(), "Lab".into(), "#347660".into(), 480, 540);
        b.profile.series_id = Some("daily".into());
        let mut other = b.clone();
        other.profile.series_id = Some("weekly".into());
        a.grid.blocks = vec![b.clone(), other.clone()];
        drop(a.update(Message::Panel(crate::Panel::Suggestions)));
        assert!(a.grid.heading(&b, 180.).1);
        drop(a.update(Message::PreviewBreak(Some("daily".into()))));
        assert!(a.grid.ghosts.is_empty());
        assert!(!a.grid.heading(&b, 180.).1);
        assert!(a.grid.heading(&other, 180.).1);
        drop(a.update(Message::PreviewBreak(None)));
        assert!(a.grid.heading(&b, 180.).1);
    });
}

#[test]
fn wiggle_moves_clock_with_card_or_alone_in_a_gap() {
    use iced::widget::canvas::Program;
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut data = Schedule::default();
    data.put(Block::titled(
        "one".into(),
        "Reading".into(),
        "#bf5620".into(),
        DAY + 540,
        DAY + 780,
    ));
    let mut grid = Grid::new(&data, 0, DAY + 690, 15);
    grid.wiggle = true;
    let size = Size::new(960., 720.);
    let bounds = Rectangle::with_size(size);
    let render = |grid: &Grid| {
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
            renderer.draw_geometry(layer);
        }
        renderer.screenshot(Size::new(960, 720), 1., Color::BLACK)
    };
    for now in [DAY + 690, DAY + 780 + 60] {
        grid.now = now;
        let mut pointer = Pointer::default();
        let mut count = 0;
        for (step, x) in [400., 413., 399., 412., 400., 415.].into_iter().enumerate() {
            let position = Point::new(x, 310.);
            let event = canvas::Event::Mouse(mouse::Event::CursorMoved { position });
            let msg = grid
                .update(
                    &mut pointer,
                    &event,
                    bounds,
                    mouse::Cursor::Available(position),
                )
                .and_then(|a| a.into_inner().0);
            if matches!(msg, Some(Message::LocateNow)) {
                assert_eq!(step, 3);
                count += 1
            }
        }
        assert_eq!(count, 1);
        let before = render(&grid);
        let start = std::time::Instant::now();
        grid.cue = wiggle::Cue::new(start).advance(start + std::time::Duration::from_millis(250));
        let during = render(&grid);
        let y = (grid.scale.fraction_at(now - DAY) * f64::from(size.height)).round() as usize;
        let row = 960 * 4;
        let clock_rows = |pixels: &[u8]| {
            pixels
                .chunks_exact(row)
                .skip(y - 18)
                .take(36)
                .filter(|r| {
                    r.as_chunks::<4>()
                        .0
                        .iter()
                        .any(|p| p[2] > 128 && p[2] > p[0].saturating_add(24))
                })
                .count()
        };
        assert!(
            clock_rows(&during) > clock_rows(&before),
            "line must rotate at {now}"
        );
        let top = (grid.scale.fraction_at(540) * f64::from(size.height)).round() as usize;
        let card = (top - 12) * row..(top + 24) * row;
        assert_eq!(before[card.clone()] != during[card], now == DAY + 690);
        grid.cue = None;
        assert!(render(&grid) == before);
    }
}

#[test]
fn wiggle_keeps_color_glyphs_in_heading_and_note() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::{Headless, Renderer as _};
    use iced_graphics::geometry::Renderer as _;
    for (start_min, end_min, now) in [(0, 405, 170), (540, 780, 690)] {
        for in_note in [false, true] {
            let mut data = Schedule::default();
            let mut block = Block::titled(
                "id".into(),
                "Lab".into(),
                "#555555".into(),
                start_min,
                end_min,
            );
            if in_note {
                block.profile.note = Some("😊".into());
            } else {
                block.profile.icon = Some("😊".into());
            }
            data.put(block);
            let mut grid = Grid::new(&data, 0, now, 15);
            grid.notes = true;
            let bounds = Rectangle::new(Point::new(0., 80.), Size::new(1440., 900.));
            let start = std::time::Instant::now();
            for scale in [1., 1.25, 2.] {
                grid.display_scale = scale;
                for ms in [0, 160, 250, 365, 550, 740] {
                    grid.cue = wiggle::Cue::new(start)
                        .advance(start + std::time::Duration::from_millis(ms));
                    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
                    renderer.with_translation(iced::Vector::new(0., bounds.y), |renderer| {
                        for layer in grid.paint(&Pointer::default(), renderer, bounds, true, None) {
                            renderer.draw_geometry(layer);
                        }
                    });
                    let reference = renderer.screenshot(
                        Size::new((1440. * scale) as u32, (980. * scale) as u32),
                        scale,
                        Color::BLACK,
                    );
                    let size = Size::new(1440., 980.);
                    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
                    let mut ui = iced_runtime::UserInterface::build(
                        iced::widget::column![
                            iced::widget::space().height(bounds.y),
                            grid.clipped_canvas()
                        ],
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
                        mouse::Cursor::Unavailable,
                    );
                    let pixels = renderer.screenshot(
                        Size::new((1440. * scale) as u32, (980. * scale) as u32),
                        scale,
                        Color::BLACK,
                    );
                    let header = (bounds.y * scale) as usize * (1440. * scale) as usize * 4;
                    assert!(
                        !pixels[..header]
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .any(|p| p[0] > 180 && p[1] > 110 && p[2] < 110),
                        "icon escaped at {ms}ms"
                    );
                    let yellow = |bytes: &[u8]| {
                        bytes
                            .as_chunks::<4>()
                            .0
                            .iter()
                            .filter(|p| p[0] > 180 && p[1] > 110 && p[2] < 110)
                            .count()
                    };
                    assert!(yellow(&reference) > 48, "color lost before clip");
                    assert_eq!(
                        yellow(&pixels[header..]),
                        yellow(&reference[header..]),
                        "visible glyph changed at {ms}ms scale {scale}"
                    );
                    if start_min == 0 && ms == 160 && !in_note {
                        assert!(
                            yellow(&reference[..header]) > 0 && yellow(&reference[header..]) > 0,
                            "icon must actually straddle the boundary"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn activity_icon_does_not_paint_above_pushed_note_bubble() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        let start = app.grid.week + 13 * 60 + 30;
        let mut schedule = Schedule::default();
        let mut back = Block::titled(
            "back".into(),
            "drsrd".into(),
            "#347660".into(),
            start,
            start + 285,
        );
        back.profile.icon = Some("😣".into());
        back.profile.note = Some("Note text".into());
        schedule.put(back);
        for (id, offset) in [("mid", 15), ("front", 15)] {
            let mut b = Block::titled(
                id.into(),
                "drsrd".into(),
                "#b4632e".into(),
                start + offset,
                start + offset + 420,
            );
            b.profile.icon = Some("😣".into());
            schedule.put(b);
        }
        app.grid.refresh(&schedule);
        let size = Size::new(1120., 640.);
        let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
        let mut ui = iced_runtime::UserInterface::build(
            app.surface(size),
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
            mouse::Cursor::Unavailable,
        );
        let image = renderer.screenshot(Size::new(1120, 640), 1., Color::BLACK);
        let boxes = app.grid.layout.get(&app.grid, size);
        let card = boxes[0].1;
        let note = corner::compact_note(&app.grid, &boxes, 0, size, false)
            .expect("pushed compact note should exist");
        let r = note.compact;
        let cx = r.x + r.width * 0.5;
        let cy = r.y + r.height * 0.5;
        let rad = 12_f32.min(r.width * 0.5).min(r.height * 0.5) - 1.5;
        let mut bubble_white = 0;
        let mut emoji_in_bubble = 0;
        let mut emoji_left_of_bubble = 0;
        for y in (r.y.ceil() as usize)..((r.y + r.height).floor() as usize) {
            for x in (card.x.ceil() as usize)..((r.x + r.width).floor() as usize) {
                let px = &image[(y * 1120 + x) * 4..][..3];
                let is_orange = px[0] > 180 && px[1] > 110 && px[2] < 110;
                let dx = x as f32 + 0.5 - cx;
                let dy = y as f32 + 0.5 - cy;
                let inside_circle = dx * dx + dy * dy <= rad * rad;
                if inside_circle {
                    if px[0] > 180 && px[1] > 190 && px[2] > 180 {
                        bubble_white += 1;
                    }
                    if is_orange {
                        emoji_in_bubble += 1;
                    }
                } else if (x as f32) < r.x.ceil() && is_orange {
                    emoji_left_of_bubble += 1;
                }
            }
        }
        assert!(
            bubble_white > 40,
            "expected white bubble pixels, got {bubble_white}"
        );
        assert!(
            emoji_left_of_bubble > 10,
            "exposed left half of emoji must stay visible, got {emoji_left_of_bubble}"
        );
        assert_eq!(
            emoji_in_bubble, 0,
            "activity emoji must not paint over compact note bubble"
        );
    });
}

#[test]
fn hiding_notes_clears_hover_targets_and_preserves_reactions() {
    crate::workflows::with_app(|a| {
        let mut data = a.session.data.clone();
        let mut b = Block::titled(
            "test".into(),
            "Read".into(),
            "#347660".into(),
            a.grid.week + 480,
            a.grid.week + 720,
        );
        b.profile.note = Some("Chapter 2".into());
        b.profile.reaction = Some("👍".into());
        b.profile.icon = Some("📚".into());
        data.schedule = Schedule::default();
        data.schedule.put(b);
        a.grid.refresh(&data.schedule);
        for visible in [true, false, true] {
            data.preferences["blockNotes"] = visible.into();
            a.grid.configure(&data, a.grid.week);
            a.grid.hot = Some(Corner(0, a.grid.week));
            let _ = a.surface(Size::new(1160., 720.));
            assert_eq!(!a.grid.note_hits.borrow().is_empty(), visible);
            assert_eq!(a.grid.reaction(&a.grid.blocks[0]), Some("👍"));
            assert_eq!(a.grid.icon(&a.grid.blocks[0]), Some("📚"));
        }
    });
}

#[test]
fn compact_note_text_does_not_bleed_through_higher_or_dragged_card() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    for note_text in ["MMMMMM", "😊 MM"] {
        crate::workflows::with_app(|app| {
            let start = app.grid.week + 480;
            let mut schedule = Schedule::default();
            let mut back = Block::titled(
                "back".into(),
                "Lab".into(),
                "#114433".into(),
                start,
                start + 240,
            );
            back.profile.note = Some(note_text.into());
            schedule.put(back);
            let front = Block::titled(
                "front".into(),
                "".into(),
                "#336699".into(),
                start + 30,
                start + 210,
            );
            schedule.put(front.clone());
            app.grid.refresh(&schedule);
            let size = Size::new(900., 640.);
            let sample_front = |app: &mut crate::App| {
                let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
                let mut ui = iced_runtime::UserInterface::build(
                    app.surface(size),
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
                    mouse::Cursor::Unavailable,
                );
                let image = renderer.screenshot(Size::new(900, 640), 1., Color::BLACK);
                let boxes = app.grid.layout.get(&app.grid, size);
                let note = corner::compact_note(&app.grid, &boxes, 0, size, false)
                    .expect("back compact note");
                let front_rect = boxes
                    .iter()
                    .find(|(i, _, _)| app.grid.display_block(*i).id == "front")
                    .unwrap()
                    .1;
                let overlap = note
                    .compact
                    .intersection(&front_rect)
                    .expect("note covered by front");
                let mut stray = 0;
                for y in
                    (overlap.y.ceil() as usize)..((overlap.y + overlap.height).floor() as usize)
                {
                    for x in
                        (overlap.x.ceil() as usize)..((overlap.x + overlap.width).floor() as usize)
                    {
                        let px = &image[(y * 900 + x) * 4..][..3];
                        // Neither dark note ink nor bright yellow emoji nor light bubble background should bleed through front (#336699).
                        if px[2] < px[0] + 10 || px[0] > 120 {
                            stray += 1;
                        }
                    }
                }
                stray
            };
            let stray_stationary = sample_front(app);
            assert_eq!(
                stray_stationary, 0,
                "stationary note `{note_text}` bled through front card: {stray_stationary}px"
            );
            app.grid.drag_preview(Some(DropPlan::Transfer(
                Transfer::Move,
                vec![front.shifted(0)],
            )));
            let stray_drag = sample_front(app);
            assert_eq!(
                stray_drag, 0,
                "note `{note_text}` bled through dragged card: {stray_drag}px"
            );
        });
    }
}

#[test]
fn reaction_stays_visible_when_zoomed_in_above_card_top() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    crate::workflows::with_app(|app| {
        let start = app.grid.week + 360;
        let mut schedule = Schedule::default();
        let mut block = Block::titled(
            "zoomed".into(),
            "Deep Work".into(),
            "#223344".into(),
            start,
            start + 360,
        );
        block.profile.reaction = Some("😊".into());
        schedule.put(block);
        app.grid.refresh(&schedule);
        // Zoom in and scroll so the card top is well above the viewport (r.y < -10)
        // while the bottom-right corner remains on screen.
        app.grid.viewport = Viewport::restore((3.0, 660), &app.grid.scale);
        let size = Size::new(900., 640.);
        let boxes = app.grid.layout.get(&app.grid, size);
        let visible = app
            .grid
            .viewport
            .visible(boxes[0].1, size.height)
            .expect("card bottom visible");
        assert!(
            visible.y < -10.,
            "card top should be off-screen: {visible:?}"
        );
        assert!(
            visible.y + visible.height < size.height,
            "card bottom should be on-screen: {visible:?}"
        );
        let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
        let mut ui = iced_runtime::UserInterface::build(
            app.surface(size),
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
            mouse::Cursor::Unavailable,
        );
        let image = renderer.screenshot(Size::new(900, 640), 1., Color::BLACK);
        let rx = (boxes[0].1.x + boxes[0].1.width - 21.).floor() as usize;
        let ry = (visible.y + visible.height - 19.).floor() as usize;
        let mut warm = 0;
        for y in ry..(ry + 18) {
            for x in rx..(rx + 18) {
                let px = &image[(y * 900 + x) * 4..][..3];
                if px[0] > 140 && px[1] > 100 && px[0] > px[2] + 40 {
                    warm += 1;
                }
            }
        }
        assert!(
            warm > 20,
            "expected reaction emoji pixels in bottom-right when zoomed in, got {warm}"
        );
    });
}

#[test]
fn clock_paints_over_reaction_emoji() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    crate::workflows::with_app(|app| {
        let start = app.grid.week + 480;
        let mut schedule = Schedule::default();
        let mut block = Block::titled(
            "react".into(),
            "Work".into(),
            "#223344".into(),
            start,
            start + 120,
        );
        block.profile.reaction = Some("😊".into());
        schedule.put(block);
        app.grid.refresh(&schedule);
        let size = Size::new(900., 640.);
        let boxes = app.grid.layout.get(&app.grid, size);
        let rect = boxes[0].1;
        // Put the current-time line directly through the center of the bottom-right reaction emoji.
        let reaction_mid_y = rect.y + rect.height - 10.;
        let minute = app
            .grid
            .scale
            .minute_at(app.grid.viewport.day(reaction_mid_y / size.height))
            .round() as i64;
        app.grid.now = app.grid.week + minute;
        let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
        let mut ui = iced_runtime::UserInterface::build(
            app.surface(size),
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
            mouse::Cursor::Unavailable,
        );
        let image = renderer.screenshot(Size::new(900, 640), 1., Color::BLACK);
        let rx = (rect.x + rect.width - 21.).floor() as usize;
        let cy = (app.grid.viewport.screen(app.grid.scale.fraction_at(minute)) * size.height)
            .round() as usize;
        let accent_row = |y: usize| {
            (rx..rx + 18)
                .filter(|&x| {
                    let px = &image[(y * 900 + x) * 4..][..3];
                    u16::from(px[2]) > u16::from(px[0]) + 25
                })
                .count()
        };
        let best = (cy.saturating_sub(2)..=cy + 2)
            .map(accent_row)
            .max()
            .unwrap_or(0);
        assert!(
            best >= 12,
            "expected blue current-time line to paint over reaction emoji, got {best}/18px"
        );
    });
}
