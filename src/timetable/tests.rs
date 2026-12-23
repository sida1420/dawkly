#[test]
fn ghost_preview_uses_destination_layout_and_only_hides_moved_sources() {
    let mut s = Schedule::default();
    for (id, start) in [("first", 60), ("second", 240)] {
        s.put(serde_json::from_value(serde_json::json!({"id":id,"activityId":"a","color":"#777777","start":start,"end":start+90})).unwrap());
    }
    let mut grid = Grid::new(&s, 0, 0, 15);
    let size = Size::new(755., 720.);
    let original = grid.layout.get(&grid, size).clone();
    let ghost = grid.blocks[0].shifted(180);
    grid.preview(vec![ghost.clone()], true);
    let moved = grid.layout.get(&grid, size).clone();
    assert_eq!(moved.len(), 2);
    assert!(moved.iter().all(|(i, _, _)| *i != 0));
    assert_ne!(moved[0].1.x, moved[1].1.x);
    assert_eq!(grid.blocks[0].start, 60);
    grid.preview(vec![ghost], false);
    assert_eq!(grid.layout.get(&grid, size).len(), 3);
    grid.preview(vec![], false);
    assert_eq!(*grid.layout.get(&grid, size), original);
}
use super::*;
#[test]
fn zoomed_pointer_down_and_move_use_the_same_coordinate_space() {
    use iced::widget::canvas::Program;
    let mut data = Schedule::default();
    data.put(
        serde_json::from_str(
            r##"{"id":"b","activityId":"a","color":"#777777","start":540,"end":705}"##,
        )
        .unwrap(),
    );
    let mut grid = Grid::new(&data, 0, 0, 15);
    grid.restore_view((2., 720));
    let mut pointer = Pointer::default();
    let bounds = Rectangle::new(Point::new(10., 90.), Size::new(755., 720.));
    let origin = Point::new(112., 300.);
    let end = Point::new(212., 360.);
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(origin),
    );
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::CursorMoved { position: end }),
        bounds,
        mouse::Cursor::Available(end),
    );
    let drag = pointer.drag.unwrap();
    assert_eq!(drag.mode, Mode::Move);
    assert_eq!(
        grid.proposal(&drag, bounds.size(), pointer.modifiers)
            .unwrap()
            .ranges(),
        [(DAY + 600, DAY + 765)]
    );
}

#[test]
fn alt_drag_proposes_the_actual_chain_and_preserves_a_nested_overlap() {
    let mut data = Schedule::default();
    for (id, start, end) in [
        ("a", 0, 30),
        ("b", 60, 120),
        ("c", 90, 100),
        ("d", 120, 150),
    ] {
        data.put(serde_json::from_value(serde_json::json!({"id":id,"activityId":"a","color":"#777777","start":start,"end":end})).unwrap());
    }
    let mut grid = Grid::new(&data, 0, 0, 15);
    grid.selected = vec![0, 2];
    let d = Drag {
        week: 0,
        generation: 1,
        edges: Default::default(),
        intent: None,
        vertical: std::cmp::Ordering::Equal,
        contact: None,
        origin: Point::new(70., 15.),
        current: Point::new(70., 60.),
        mode: Mode::Move,
        hit: Some(0),
    };
    let size = Size::new(755., 1440.);
    let m = keyboard::Modifiers::ALT;
    assert_eq!(
        grid.proposal(&d, size, m).unwrap().ranges(),
        [(45, 75), (75, 135), (135, 165)]
    );
}
#[test]
fn adaptive_drag_uses_the_painted_times() {
    let mut data = Schedule::default();
    data.put(
        serde_json::from_str(
            r##"{"id":"1","activityId":"a","color":"#777777","start":540,"end":1020}"##,
        )
        .unwrap(),
    );
    let mut grid = Grid::new(&data, 0, 0, 15);
    grid.scale = DayScale::for_schedule(&data, 0, 2.);
    let size = Size::new(755., 720.);
    let rect = grid.layout.get(&grid, size)[0].1;
    assert!(rect.height > 240.);
    let drag = Drag {
        week: 0,
        generation: 1,
        edges: Default::default(),
        intent: None,
        vertical: std::cmp::Ordering::Equal,
        contact: None,
        origin: rect.position(),
        current: Point::new(rect.x, rect.y + rect.height),
        mode: Mode::Create,
        hit: None,
    };
    assert_eq!(
        grid.proposal(&drag, size, keyboard::Modifiers::empty())
            .unwrap()
            .ranges(),
        [(540, 1020)]
    );
}

#[test]
fn cross_midnight_and_minimum_resize() {
    let mut data = Schedule::default();
    let block: Block = serde_json::from_str(
        r##"{"id":"1","activityId":"a","color":"#777777","start":1380,"end":1500}"##,
    )
    .unwrap();
    data.put(block);
    let g = Grid::new(&data, 0, 0, 15);
    let size = Size::new(755., 720.);
    let parts = g.layout.get(&g, size).clone();
    assert_eq!(parts.len(), 2);
    assert_eq!(parts[0].1.height, 30.);
    let d = Drag {
        week: 0,
        generation: 1,
        edges: Default::default(),
        intent: None,
        vertical: std::cmp::Ordering::Equal,
        contact: None,
        origin: Point::new(100., 690.),
        current: Point::new(100., 720.),
        mode: Mode::Start,
        hit: Some(0),
    };
    assert_eq!(
        g.proposal(&d, size, keyboard::Modifiers::empty())
            .unwrap()
            .ranges(),
        [(1440, 1500)]
    );
    let d = Drag {
        hit: None,
        current: Point::new(210., 60.),
        ..d
    };
    assert_eq!(
        g.proposal(&d, size, keyboard::Modifiers::empty())
            .unwrap()
            .ranges(),
        [(1380, 1560)]
    );
}
#[test]
fn fine_drag_tracks_grid_minutes_until_shift_is_released() {
    use iced::widget::canvas::Program;
    let grid = Grid::new(&Schedule::default(), 0, 0, 15);
    let mut pointer = Pointer::default();
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(755., 720.));
    let mut update = |event, y| {
        let _ = grid.update(
            &mut pointer,
            &event,
            bounds,
            mouse::Cursor::Available(Point::new(100., y)),
        );
        grid.proposal(
            pointer.drag.as_ref().unwrap(),
            bounds.size(),
            pointer.modifiers,
        )
        .map(|p| p.ranges())
    };
    let shift = |m| canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(m));
    let mv = |y| {
        canvas::Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(100., y),
        })
    };
    update(
        canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        60.,
    );
    assert_eq!(update(mv(92.), 92.).unwrap(), [(120, 180)]);
    update(shift(keyboard::Modifiers::SHIFT), 92.);
    assert_eq!(update(mv(99.), 99.).unwrap(), [(120, 198)]);
    assert_eq!(
        update(shift(keyboard::Modifiers::empty()), 99.).unwrap(),
        [(120, 195)]
    );
    assert_eq!(
        update(
            canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)),
            99.
        )
        .unwrap(),
        [(120, 195)]
    );
}

#[test]
fn holding_right_edge_turns_once_and_retains_the_original_group() {
    let mut s = Schedule::default();
    for (id, start) in [("a", 60), ("b", 120)] {
        s.put(serde_json::from_value(serde_json::json!({"id":id,"activityId":"a","color":"#777777","start":start,"end":start+30})).unwrap());
    }
    let mut g = Grid::new(&s, 0, 0, 15);
    g.selected = vec![0, 1];
    let size = Size::new(755., 1440.);
    let mods = keyboard::Modifiers::empty();
    let mut drag = Drag {
        week: 0,
        generation: g.generation,
        origin: Point::new(100., 75.),
        current: Point::new(751., 75.),
        intent: Some(Transfer::Move),
        vertical: std::cmp::Ordering::Equal,
        contact: None,
        edges: Default::default(),
        mode: Mode::Move,
        hit: Some(1),
    };
    let t = iced::time::Instant::now();
    let _ = g.watch_edges(&mut drag, size, t, mods);
    assert_eq!(drag.week, 0);
    let t = t + iced::time::Duration::from_millis(501);
    let _ = g.watch_edges(&mut drag, size, t, mods);
    assert_eq!(drag.week, WEEK);
    g.week = WEEK;
    g.refresh(&s);
    assert!(g.blocks.is_empty());
    drag.current = Point::new(100., 75.);
    drag.intent = Some(Transfer::Push);
    assert_eq!(
        g.proposal(&drag, size, mods).unwrap().ranges(),
        [(WEEK + 120, WEEK + 150)]
    );
    drag.intent = Some(Transfer::Move);
    assert_eq!(
        g.proposal(&drag, size, mods).unwrap().ranges(),
        [(WEEK + 60, WEEK + 90), (WEEK + 120, WEEK + 150)]
    );
}
#[test]
fn hidden_rows_do_not_steal_activity_clicks() {
    let s: Schedule = serde_json::from_str(include_str!("../../assets/demo.json")).unwrap();
    let mut g = Grid::new(&s, 0, 0, 15);
    let b = &s.blocks[0];
    g.descriptions = true;
    assert_eq!(g.card_part(b, 60., 22.), CardPart::Time);
    assert_eq!(g.card_part(b, 60., 35.), CardPart::Description);
    assert_eq!(g.card_part(b, 100., 64.), CardPart::Description);
    assert_eq!(g.card_part(b, 25., 20.), CardPart::Activity);
    g.times = false;
    assert_eq!(g.card_part(b, 60., 22.), CardPart::Description);
}
#[test]
fn live_drag_is_on_top_without_changing_final_layout() {
    let mut schedule = Schedule::default();
    for (id, start) in [("moving", 60), ("later", 300)] {
        schedule.put(serde_json::from_value(serde_json::json!({"id":id,"activityId":"a","color":"#777777","start":start,"end":start+120})).unwrap());
    }
    let mut grid = Grid::new(&schedule, 0, 0, 15);
    let size = Size::new(1100., 900.);
    let before = grid.layout.get(&grid, size).clone();
    for op in [Transfer::Move, Transfer::Copy] {
        let preview = grid.blocks[0].shifted(195);
        grid.preview(vec![preview.clone()], op != Transfer::Copy);
        let expected = grid.layout.get(&grid, size).clone();
        grid.drag_preview(Some(DropPlan::Transfer(op, vec![preview])));
        let live = grid.layout.get(&grid, size);
        assert_eq!(live.last().unwrap().0, grid.blocks.len());
        assert_eq!(live.len(), expected.len());
        assert!(live.iter().all(|card| expected.contains(card)));
        drop(live);
        grid.drag_preview(None);
        assert_eq!(*grid.layout.get(&grid, size), before);
    }
    grid.drag_preview(Some(DropPlan::Resize(0, 60, 360)));
    assert_eq!(grid.layout.get(&grid, size).last().unwrap().0, 2);
}
#[test]
fn draft_keeps_drag_box_and_leaves_other_cards_in_place() {
    let mut schedule = Schedule::default();
    schedule.put(serde_json::from_value(serde_json::json!({"id":"existing","activityId":"a","color":"#777777","start":480,"end":720})).unwrap());
    let mut grid = Grid::new(&schedule, 0, 0, 15);
    for zoom in [1., 2.] {
        grid.restore_view((zoom, 600));
        let size = Size::new(751., 633.);
        let before = grid.layout.get(&grid, size).clone();
        let mut draft = grid.blocks[0].clone();
        draft.id.clear();
        draft.start = 525;
        draft.end = DAY + 120;
        grid.creation_preview(draft.clone());
        let layout = grid.layout.get(&grid, size);
        assert_eq!(layout[0], before[0]);
        assert_eq!(layout.len(), 3);
        for (i, base) in [0, DAY].into_iter().enumerate() {
            let expected =
                layout::draft_rect(&grid, grid.surface(size), base, draft.start, draft.end);
            assert_eq!(layout[i + 1], (1, expected, base));
        }
        drop(layout);
        grid.preview(vec![], false);
    }
}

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
fn fast_drag_preserves_press_when_iced_batches_the_cursor_position() {
    use iced::widget::canvas::Program;
    let grid = Grid::new(&Schedule::default(), 0, 0, 15);
    let mut pointer = Pointer::default();
    let bounds = Rectangle::new(Point::new(10., 80.), Size::new(755., 720.));
    let start = Point::new(110., 297.5);
    let end = Point::new(110., 432.5);
    for event in [
        mouse::Event::CursorMoved { position: start },
        mouse::Event::ButtonPressed(mouse::Button::Left),
        mouse::Event::CursorMoved { position: end },
    ] {
        let _ = grid.update(
            &mut pointer,
            &canvas::Event::Mouse(event),
            bounds,
            mouse::Cursor::Available(end),
        );
    }
    let d = pointer.drag.as_ref().unwrap();
    assert_eq!(
        grid.proposal(d, bounds.size(), pointer.modifiers)
            .unwrap()
            .ranges(),
        [(435, 705)]
    );
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(end),
    );
    assert!(pointer.drag.is_none());
}
#[test]
fn grid_rules_are_single_device_pixels() {
    use iced::{Color, Font, Pixels, Vector};
    use iced_core::renderer::{Headless, Renderer as _};
    use iced_graphics::geometry::Renderer as _;
    let mut grid = Grid::new(&Schedule::default(), 0, -1, 15);
    grid.slot = Some(0); // keep the empty-week hint off the scan lines
    let bounds = Rectangle::new(Point::new(12., 79.5), Size::new(1126., 704.));
    for scale in [1.25_f32, 1., 1.5, 1.75, 2.] {
        grid.display_scale = scale;
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
            for layer in grid.paint(&Pointer::default(), renderer, bounds, true, None) {
                renderer.draw_geometry(layer);
            }
        });
        let size = Size::new((1150. * scale) as u32, (800. * scale) as u32);
        let image = renderer.screenshot(size, scale, Color::BLACK);
        let is_line = |x: u32, y: u32| {
            let index = ((y * size.width + x) * 4) as usize;
            let c = crate::style::colors(true);
            [c.grid, c.line]
                .iter()
                .any(|color| image[index..index + 3] == color.into_rgba8()[..3])
        };
        let check = |axis: &str, expected: usize, values: Vec<bool>| {
            let widths: Vec<_> = values
                .split(|v| !v)
                .filter(|r| !r.is_empty())
                .map(|r| r.len())
                .collect();
            assert_eq!(widths, vec![1; expected], "{axis} at {scale}×");
        };
        // The sheet frame and header own the perimeter. The canvas draws
        // 23 interior hours, the ruler separator and six day separators.
        check(
            "hours",
            23,
            (0..size.height)
                .map(|y| is_line((305. * scale) as u32, y))
                .collect(),
        );
        check(
            "days",
            7,
            (0..size.width)
                .map(|x| is_line(x, (94. * scale) as u32))
                .collect(),
        );
    }
}

#[test]
fn moving_hover_time_leaves_no_trail() {
    use iced::{Color, Font, Pixels};
    use iced_graphics::{damage, geometry::Renderer as _, Viewport};
    use iced_tiny_skia::Layer;
    let mut grid = Grid::new(&Schedule::default(), 0, -1, 15);
    grid.slot = Some(0);
    let bounds = Rectangle::with_size(Size::new(640., 480.));
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        grid.display_scale = scale;
        let size = Size::new((640. * scale) as u32, (480. * scale) as u32);
        let viewport = Viewport::with_physical_size(size, scale);
        let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
        let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
        let mut previous = Vec::new();
        let mut original = Vec::new();
        for step in 0..=51 {
            let mut renderer = Renderer::new(Font::default(), Pixels(14.));
            let x = step as f32 / scale;
            let cursor = (1..=50)
                .contains(&step)
                .then(|| Point::new(136. + x, 96. + x * 0.6));
            for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, cursor) {
                renderer.draw_geometry(layer);
            }
            let changes = damage::diff(
                &previous,
                renderer.layers(),
                |l| vec![l.bounds],
                Layer::damage,
            );
            previous = renderer.layers().to_vec();
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &damage::group(changes, bounds),
                Color::BLACK,
            );
            if step == 0 {
                original = pixels.data().to_vec();
            }
            if step == 50 {
                assert!(pixels.data() != original);
                let stride = size.width as usize * 4;
                let behind = ((150. + x - 2.) * scale) as usize * 4;
                for (row, clean) in pixels
                    .data()
                    .chunks_exact(stride)
                    .zip(original.chunks_exact(stride))
                {
                    assert!(
                        row[..behind] == clean[..behind],
                        "trail while moving at {scale}×"
                    );
                }
            }
        }
        assert!(
            pixels.data() == original,
            "residual pixels after hover at {scale}×"
        );
    }
}
#[test]
fn dragged_group_retains_selection_and_slot_anchor() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let render = |grid: &Grid| {
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        let bounds = Rectangle::new(Point::new(12., 80.), Size::new(755., 720.));
        for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
            renderer.draw_geometry(layer);
        }
        renderer.screenshot(Size::new(755u32, 720u32), 1., Color::BLACK)
    };
    let mut s = Schedule::default();
    for t in [60, DAY + 60] {
        s.put(Block::titled(
            t.to_string(),
            "Lab".into(),
            "#777777".into(),
            t,
            t + 120,
        ))
    }
    let mut live = Grid::new(&s, 0, -1, 15);
    live.selected = vec![0, 1];
    for b in &mut s.blocks {
        *b = b.shifted(180);
    }
    live.drag_preview(Some(DropPlan::Transfer(Transfer::Move, s.blocks.clone())));
    let mut after = Grid::new(&s, 0, -1, 15);
    after.selected = vec![0, 1];
    let group = render(&after);
    assert!(render(&live) == group);
    after.selected.truncate(1);
    let single = render(&after);
    // A gray block stays gray when selected alone. A group uses the blue accent.
    let changed: Vec<_> = single
        .as_chunks::<4>()
        .0
        .iter()
        .zip(group.as_chunks::<4>().0.iter())
        .filter(|(a, b)| a != b)
        .collect();
    assert!(changed.len() > 100);
    assert!(changed
        .iter()
        .all(|(a, _)| a[0].abs_diff(a[2]) <= 9 && a[0] < 128));
    assert!(changed.iter().any(|(_, b)| b[2].saturating_sub(b[0]) > 60));
    let slot = live.anchor(660).unwrap();
    assert_eq!(slot.x, 12. + live.gutter());
    assert_eq!(slot.y, 410.);
    assert_eq!(transfer_selection(Transfer::Push, 2), 1);
}

#[test]
fn drag_guide_and_clock_repaint_cleanly() {
    use iced::{Color, Font, Pixels};
    use iced_graphics::{damage, geometry::Renderer as _, Viewport};
    use iced_tiny_skia::Layer;
    let mut schedule = Schedule::default();
    for id in ["left", "right"] {
        schedule.put(Block::titled(
            id.into(),
            "Lab".into(),
            "#b4632e".into(),
            DAY,
            DAY + 615,
        ));
    }
    let mut grid = Grid::new(&schedule, 0, -1, 15);
    grid.slot = Some(0);
    let bounds = Rectangle::with_size(Size::new(640., 480.));
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        grid.display_scale = scale;
        let size = Size::new((640. * scale) as u32, (480. * scale) as u32);
        let viewport = Viewport::with_physical_size(size, scale);
        let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
        let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
        let mut previous = Vec::new();
        let mut original = Vec::new();
        let mut pointer = Pointer::default();

        grid.now = -1;
        for step in 0..=30 {
            let start = std::time::Instant::now();
            grid.cue = (step == 29)
                .then(|| super::wiggle::Cue::new(start))
                .and_then(|c| c.advance(start + std::time::Duration::from_millis(250)));
            if (17..=28).contains(&step) {
                grid.now = DAY + 490 + step;
            }
            let mut renderer = Renderer::new(Font::default(), Pixels(14.));
            // Cross the whole week, reverse, then clear every cached segment.
            let point = Point::new(
                if (5..=10).contains(&step) { 605. } else { 200. },
                255. - step as f32 * 9.,
            );
            if step == 1 {
                use iced::widget::canvas::Program;
                let start = Point::new(105., 75.);
                let _ = grid.update(
                    &mut pointer,
                    &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                    bounds,
                    mouse::Cursor::Available(start),
                );
                assert!(pointer.drag.is_some());
            }
            if let Some(d) = &mut pointer.drag {
                d.current = point;
            }
            if step == 16 {
                pointer.drag = None;
            }
            for layer in grid.paint(&pointer, &renderer, bounds, true, None) {
                renderer.draw_geometry(layer);
            }
            let changes = damage::diff(
                &previous,
                renderer.layers(),
                |l| vec![l.bounds],
                Layer::damage,
            );
            previous = renderer.layers().to_vec();
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &damage::group(changes, bounds),
                Color::BLACK,
            );
            if step == 0 {
                original = pixels.data().to_vec();
            }
            if step == 16 {
                assert!(
                    original == pixels.data(),
                    "residual pixels after drag at {scale}"
                );
            }
            if step == 28 {
                original = pixels.data().to_vec();
            }
            if step == 29 {
                assert!(original != pixels.data(), "cue did not move at {scale}");
            }
            if step == 30 {
                assert!(
                    original == pixels.data(),
                    "residual pixels after cue at {scale}"
                );
            }
            if (17..=28).contains(&step) {
                let day = (bounds.width - grid.gutter()) / 7.;
                let x = grid.gutter() + day;
                let y = (grid.viewport.screen(grid.scale.fraction_at(grid.now - DAY))
                    * bounds.height
                    * scale)
                    .round() as u32;
                for col in
                    ((x + 10.) * scale).ceil() as u32..((x + day - 1.) * scale).floor() as u32
                {
                    for row in y - 1..=y + 1 {
                        let c = pixels.pixel(col, row).unwrap();
                        assert_eq!(
                            c.green() > 180,
                            row == y,
                            "clock at {scale}× step {step}, ({col},{row}) {c:?}"
                        );
                    }
                }
            }
            if step == 15 {
                assert!(original != pixels.data());
                let clean = pixels.data().to_vec();
                renderer.draw(
                    &mut pixels.as_mut(),
                    &mut mask,
                    &viewport,
                    &[bounds],
                    Color::BLACK,
                );
                assert!(clean == pixels.data(), "drag trail at {scale}");
            }
        }
    }
}

#[test]
fn clock_paints_over_activity_icon() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    let mut data = Schedule::default();
    let mut block = Block::titled("id".into(), "Lab".into(), "#555555".into(), 0, 405);
    block.profile.icon = Some("🧨".into());
    data.put(block);
    let mut grid = Grid::new(&data, 0, 24, 15);
    let size = Size::new(1120., 720.);
    let theme = crate::style::theme(true);
    for scale in [1., 1.25, 1.5, 2.] {
        grid.display_scale = scale;
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        let mut ui = iced_runtime::UserInterface::build(
            grid.clipped_canvas(),
            size,
            Default::default(),
            &mut renderer,
        );
        ui.draw(
            &mut renderer,
            &theme,
            &iced_core::renderer::Style {
                text_color: theme.palette().text,
            },
            mouse::Cursor::Unavailable,
        );
        let width = (size.width * scale) as u32;
        let pixels = renderer.screenshot(
            Size::new(width, (size.height * scale) as u32),
            scale,
            Color::BLACK,
        );
        let at = |x: f32, y: usize| {
            let offset = (y * width as usize + ((grid.gutter() + x) * scale) as usize) * 4;
            &pixels[offset..offset + 3]
        };
        let y = (12. * scale).round() as usize;
        let line = at(80., y);
        assert!(line[2] > line[0] + 30, "missing clock at {scale}x");
        for x in 9..23 {
            assert_eq!(at(x as f32, y), line, "clock obscured at x={x}, {scale}x");
        }
        assert!(
            (5..21).any(|row| (9..23).any(|x| {
                let rgb = at(x as f32, (row as f32 * scale) as usize);
                rgb[0] > 180 && rgb[1] < 110
            })),
            "missing icon at {scale}x"
        );
    }
}

#[test]
fn activity_emoji_stays_inside_scrolled_timetable() {
    use iced::{Color, Font, Pixels, Vector};
    use iced_core::renderer::{Headless, Renderer as _};
    use iced_graphics::geometry::Renderer as _;
    let mut schedule = Schedule::default();
    let mut block = Block::titled("id".into(), "drsrd".into(), "#555555".into(), 0, 405);
    block.profile.icon = Some("😣".into());
    schedule.put(block);
    let mut grid = Grid::new(&schedule, 0, -1, 15);
    let bounds = Rectangle::new(Point::new(12., 100.), Size::new(720., 480.));
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        grid.display_scale = scale;
        for start in [0, 17, 120] {
            grid.restore_view((2., 360 + start));
            let mut renderer = Renderer::new(Font::default(), Pixels(14.));
            renderer.with_translation(Vector::new(bounds.x, bounds.y), |renderer| {
                for layer in grid.paint(&Pointer::default(), renderer, bounds, true, None) {
                    renderer.draw_geometry(layer);
                }
            });
            let size = Size::new((750. * scale) as u32, (600. * scale) as u32);
            let pixels = renderer.screenshot(size, scale, Color::BLACK);
            let header = (bounds.y * scale) as usize * size.width as usize * 4;
            let colorful = |bytes: &[u8]| {
                bytes
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0].abs_diff(p[2]) > 90)
            };
            assert!(
                !colorful(&pixels[..header]),
                "escaped icon at {start} min, {scale}x"
            );
            if start == 0 {
                assert!(colorful(&pixels[header..]), "missing icon at {scale}x");
            }
        }
    }
}
#[test]
fn drag_outline_survives_contact_and_return_to_the_origin() {
    use iced::widget::canvas::Program;
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut data = Schedule::default();
    for start in [390, 765] {
        data.put(Block::titled(
            start.to_string(),
            "Lab".into(),
            "#347660".into(),
            start,
            start + 375,
        ));
    }
    let mut grid = Grid::new(&data, 0, -1, 15);
    let mut state = Pointer::default();
    let bounds = Rectangle::with_size(Size::new(755., 1440.));
    let origin = Point::new(100., 900.);
    let event = |grid: &Grid, state: &mut Pointer, at, event| {
        grid.update(
            state,
            &canvas::Event::Mouse(event),
            bounds,
            mouse::Cursor::Available(at),
        )
        .and_then(|a| a.into_inner().0)
    };
    event(
        &grid,
        &mut state,
        origin,
        mouse::Event::ButtonPressed(mouse::Button::Left),
    );
    for delta in [-375., -15., 0., 15., 0.] {
        let position = Point::new(origin.x, origin.y + delta);
        let Some(Message::Drag(plan)) = event(
            &grid,
            &mut state,
            position,
            mouse::Event::CursorMoved { position },
        ) else {
            panic!("missing drag")
        };
        grid.drag_preview(plan);
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        for layer in grid.paint(&state, &renderer, bounds, true, None) {
            renderer.draw_geometry(layer);
        }
        let pixels = renderer.screenshot(Size::new(755, 1440), 1., Color::BLACK);
        // Sample the right edge away from the left stripe, label and handles.
        let y = (900. + delta) as usize;
        let green = |x| pixels[4 * (755 * y + x) + 1];
        assert!(
            green(146).max(green(147)) > green(140) + 12,
            "outline lost at {delta}"
        );
    }
    let released = event(
        &grid,
        &mut state,
        origin,
        mouse::Event::ButtonReleased(mouse::Button::Left),
    );
    assert!(matches!(released, Some(Message::AbortGesture)));
}

#[test]
fn marquee_outlines_follow_the_pointer_before_release() {
    use iced::widget::canvas::Program;
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut data = Schedule::default();
    for start in [60, 180] {
        data.put(Block::titled(
            start.to_string(),
            "Lab".into(),
            "#347660".into(),
            start,
            start + 120,
        ));
    }
    let grid = Grid::new(&data, 0, -1, 15);
    let bounds = Rectangle::with_size(Size::new(755., 1440.));
    let mut state = Pointer::default();
    let event = |state: &mut Pointer, at, event| {
        grid.update(
            state,
            &canvas::Event::Mouse(event),
            bounds,
            mouse::Cursor::Available(at),
        )
        .and_then(|a| a.into_inner().0)
    };
    event(
        &mut state,
        Point::new(170., 110.),
        mouse::Event::ButtonPressed(mouse::Button::Right),
    );
    for (x, active) in [(105., true), (160., false), (105., true)] {
        let position = Point::new(x, 240.);
        event(&mut state, position, mouse::Event::CursorMoved { position });
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        for layer in grid.paint(&state, &renderer, bounds, true, None) {
            renderer.draw_geometry(layer);
        }
        let pixels = renderer.screenshot(Size::new(755, 1440), 1., Color::BLACK);
        for y in [60, 180] {
            let blue = |row: usize| pixels[4 * (755 * row + 80) + 2];
            assert_eq!(blue(y).max(blue(y - 1)) > 125, active, "{x} {y}");
        }
        assert!(grid.selected.is_empty());
    }
    let Some(Message::Group(ids)) = event(
        &mut state,
        Point::new(105., 240.),
        mouse::Event::ButtonReleased(mouse::Button::Right),
    ) else {
        panic!("expected group")
    };
    assert_eq!(ids, vec![0, 1]);
}

#[test]
fn dragging_another_card_replaces_the_old_highlight_until_cancel() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut data = Schedule::default();
    for start in [60, 240, 420] {
        data.put(Block::titled(
            start.to_string(),
            "Lab".into(),
            "#347660".into(),
            start,
            start + 120,
        ));
    }
    let mut grid = Grid::new(&data, 0, -1, 15);
    let render = |g: &Grid| {
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        for layer in g.paint(
            &Pointer::default(),
            &renderer,
            Rectangle::with_size(Size::new(755., 720.)),
            true,
            None,
        ) {
            renderer.draw_geometry(layer);
        }
        renderer.screenshot(Size::new(755, 720), 1., Color::BLACK)
    };
    let plain = render(&grid);
    grid.selected = vec![0, 1];
    grid.focus = Some(1);
    let selected = render(&grid);
    let rows = 755 * 4 * 190;
    assert!(plain[..rows] != selected[..rows]);
    for plan in [
        DropPlan::Transfer(Transfer::Move, vec![grid.blocks[2].shifted(30)]),
        DropPlan::Resize(2, 420, 600),
    ] {
        grid.drag_preview(Some(plan));
        assert!(
            render(&grid)[..rows] == plain[..rows],
            "old highlight painted during drag"
        );
        grid.drag_preview(None);
        assert!(render(&grid) == selected);
    }

    // On an exact overlap, changing the rear card must change the visible
    // color inside the moving card, without replacing its own fill.
    grid.drag_preview(Some(DropPlan::Transfer(
        Transfer::Move,
        vec![grid.blocks[2].shifted(-360)],
    )));
    let overlap = grid.layout.get(&grid, Size::new(755., 720.));
    let front = overlap.last().unwrap().1;
    let behind = overlap[0].1;
    let area = front.intersection(&behind).unwrap();
    drop(overlap);
    let sample = |grid: &Grid| {
        let offset = 4 * (755 * 78 + (area.x + area.width / 2.) as usize);
        render(grid)[offset]
    };
    grid.blocks[0].color = "#ff0000".into();
    grid.clear_render_data();
    let red = sample(&grid);
    grid.blocks[0].color = "#0000ff".into();
    grid.clear_render_data();
    let blue = sample(&grid);
    assert!(
        (7..=12).contains(&red.saturating_sub(blue)),
        "{red}, {blue}"
    );

    // Only an unselected card covering a highlighted one should fade.
    grid.drag_preview(None);
    grid.blocks[2] = grid.blocks[2].shifted(-360);
    grid.clear_render_data();
    grid.focus = None;
    grid.selected.clear();
    let opaque = sample(&grid);
    grid.selected = vec![0];
    assert_eq!(sample(&grid), blue);
    for ids in [vec![1], vec![2], vec![0, 2]] {
        grid.selected = ids;
        assert_eq!(sample(&grid), opaque);
    }
    assert_ne!(opaque, blue);

    grid.blocks[1] = grid.blocks[1].shifted(-180);
    grid.clear_render_data();
    let boxes = grid.layout.get(&grid, Size::new(755., 720.));
    let [(rear, _, _), (middle, mid, _), (front, top, _)] = boxes[..] else {
        panic!("expected three cards")
    };
    drop(boxes);
    grid.blocks[rear].color = "#ff0000".into();
    grid.blocks[middle].color = "#00ff00".into();
    grid.blocks[front].color = "#0000ff".into();
    let sample_pair = |g: &Grid| {
        let image = render(g);
        [mid.x + (top.x - mid.x) / 2., top.x + top.width / 2.]
            .map(|x| image[4 * (755 * 78 + x as usize) + 1])
    };
    grid.selected.clear();
    let [solid, covered] = sample_pair(&grid);
    grid.selected = vec![middle];
    let [selected, through] = sample_pair(&grid);
    assert_eq!(selected, solid);
    assert!(through > covered);
    grid.selected.clear();
    grid.focus = Some(middle);
    assert_eq!(sample_pair(&grid), [solid, through]);
}

#[test]
fn wrapped_description_click_dispatches_only_the_url_under_the_pointer() {
    use iced::widget::canvas::Program;
    let mut data = Schedule::default();
    let mut b = Block::titled("x".into(), "Lab".into(), "#347660".into(), 0, 600);
    b.profile.description = Some("https://one.example\ntwo.com/path0123456789".into());
    data.put(b);
    let mut grid = Grid::new(&data, 0, -1, 15);
    grid.descriptions = true;
    let bounds = Rectangle::with_size(Size::new(755., 720.));
    let mut state = Pointer::default();
    let renderer = Renderer::new(iced::Font::default(), iced::Pixels(14.));
    grid.paint(&state, &renderer, bounds, true, None);
    let mut urls = Vec::new();
    for y in (38..155).step_by(14) {
        let p = Point::new(grid.gutter() + 10., y as f32);
        for event in [
            mouse::Event::ButtonPressed(mouse::Button::Left),
            mouse::Event::ButtonReleased(mouse::Button::Left),
        ] {
            if let Some(Message::Link(url)) = grid
                .update(
                    &mut state,
                    &canvas::Event::Mouse(event),
                    bounds,
                    mouse::Cursor::Available(p),
                )
                .and_then(|a| a.into_inner().0)
            {
                urls.push(url.to_string());
            }
        }
    }
    assert!(urls.len() >= 3 && urls.len() < 9, "{urls:?}");
    urls.dedup();
    assert_eq!(
        urls,
        ["https://one.example/", "https://two.com/path0123456789"]
    );
}

#[test]
fn drag_modifiers_change_the_live_preview_and_drop_together() {
    use iced::widget::canvas::Program;
    use keyboard::Modifiers;
    let mut data = Schedule::default();
    for (id, start, end) in [("a", 60, 120), ("b", 150, 210), ("c", 210, 270)] {
        data.put(Block::titled(
            id.into(),
            id.into(),
            "#777777".into(),
            start,
            end,
        ));
    }
    let grid = Grid::new(&data, 0, 0, 15);
    let bounds = Rectangle::new(Point::ORIGIN, Size::new(755., 720.));
    let mut pointer = Pointer::default();
    let start = Point::new(100., 45.);
    let end = Point::new(100., 86.);
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(start),
    );
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::CursorMoved { position: end }),
        bounds,
        mouse::Cursor::Available(end),
    );
    for (mods, expected) in [
        (Modifiers::ALT, vec![(135, 195), (195, 255), (255, 315)]),
        (
            Modifiers::ALT | Modifiers::SHIFT,
            vec![(142, 202), (202, 262), (262, 322)],
        ),
        (Modifiers::SHIFT, vec![(142, 202)]),
        (Modifiers::empty(), vec![(135, 195)]),
    ] {
        let _ = grid.update(
            &mut pointer,
            &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(mods)),
            bounds,
            mouse::Cursor::Available(end),
        );
        let drag = pointer.drag.as_ref().unwrap();
        for preview in [true, false] {
            assert_eq!(
                grid.plan(drag, bounds.size(), pointer.modifiers, preview, &mut None)
                    .unwrap()
                    .ranges(),
                expected
            );
        }
    }
}

#[test]
#[ignore = "release-only drag timing, run serially"]
fn drag_render_cost() {
    use iced::{Color, Font, Pixels};
    use iced_graphics::{damage, geometry::Renderer as _, Viewport};
    use iced_tiny_skia::Layer;
    use std::time::{Duration, Instant};
    for (copies, days) in [(1, 0), (3, 0), (1, 1), (1, 2), (1, 7)] {
        let mut schedule: Schedule =
            serde_json::from_str(include_str!("../../assets/demo.json")).unwrap();
        let week = schedule
            .blocks
            .iter()
            .map(|b| b.start)
            .min()
            .unwrap()
            .div_euclid(DAY)
            * DAY;
        let originals = schedule.blocks.clone();
        for n in 1..copies {
            for b in &originals {
                let mut b = b.shifted(n * 63);
                b.id = format!("{}-{n}", b.id);
                schedule.put(b);
            }
        }
        let mut grid = Grid::new(&schedule, week, week + DAY + 280, 15);
        let bounds = Rectangle::with_size(Size::new(1120., 700.));
        let scale = 1.25;
        grid.display_scale = scale;
        let size = Size::new(1400, 875);
        let viewport = Viewport::with_physical_size(size, scale);
        let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
        let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
        let mut previous = Vec::new();
        let mut renderer = Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
        let block = grid.blocks[0].clone();
        let mut pointer = Pointer::default();
        if days > 0 {
            pointer.drag = Some(Drag {
                week,
                generation: grid.generation,
                edges: Default::default(),
                intent: None,
                vertical: std::cmp::Ordering::Equal,
                contact: None,
                origin: Point::new(100., 50.),
                current: Point::ORIGIN,
                mode: Mode::Create,
                hit: None,
            });
        }
        let mut timings = Vec::new();
        let mut build = Duration::ZERO;
        let mut area = 0.;
        for step in 0..66 {
            let start = Instant::now();
            if let Some(d) = &mut pointer.drag {
                d.current = Point::new(
                    100. + (days - 1) as f32 * 152.,
                    150. + (step % 43) as f32 * 10.,
                );
            } else {
                let target = week + (step / 22) * DAY + 240 + (step % 22) * 30;
                grid.drag_preview(Some(DropPlan::Transfer(
                    Transfer::Move,
                    vec![block.shifted(target - block.start)],
                )));
            }
            iced_core::Renderer::reset(&mut renderer, bounds);
            for layer in grid.paint(&pointer, &renderer, bounds, true, None) {
                renderer.draw_geometry(layer);
            }
            let changes = damage::diff(
                &previous,
                renderer.layers(),
                |l| vec![l.bounds],
                Layer::damage,
            );
            previous = renderer.layers().to_vec();
            let damage = damage::group(changes, bounds);
            let prepared = start.elapsed();
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &damage,
                Color::BLACK,
            );
            if step >= 6 {
                timings.push(start.elapsed());
                build += prepared;
                area += damage.iter().map(|r| r.width * r.height).sum::<f32>()
                    / (bounds.width * bounds.height);
            }
        }
        timings.sort();
        eprintln!(
            "{} blocks, create days {days}, median {:?}, p90 {:?}, mean prepare {:?}, repaint {:.1}%",
            grid.blocks.len(),
            timings[30],
            timings[54],
            build / 60,
            area * 100. / 60.
        );
    }
}

#[test]
fn push_keeps_the_contact_side_until_separation() {
    use iced::widget::canvas::Program;
    let mut s = Schedule::default();
    for (id, start, end) in [("a", 120, 180), ("b", 240, 270), ("c", 270, 300)] {
        s.put(Block::titled(
            id.into(),
            id.into(),
            "#347660".into(),
            start,
            end,
        ));
    }
    let grid = Grid::new(&s, 0, -1, 15);
    let mut pointer = Pointer {
        modifiers: keyboard::Modifiers::ALT,
        ..Default::default()
    };
    let bounds = Rectangle::with_size(Size::new(755., 1440.));
    let pos = |y| Point::new(100., y);
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(pos(150.)),
    );
    for (y, expected) in [
        // Down into b and c, then back out without flinging them above a.
        (270., vec![(240, 300), (300, 330), (330, 360)]),
        (255., vec![(225, 285), (285, 315), (315, 345)]),
        (225., vec![(195, 255), (255, 285), (285, 315)]),
        (210., vec![(180, 240)]),
        (2., vec![(0, 60)]),
        // Clear both cards and approach from below during the same drag.
        (345., vec![(315, 375)]),
        (270., vec![(240, 300), (210, 240), (180, 210)]),
        (285., vec![(255, 315), (225, 255), (195, 225)]),
        (315., vec![(285, 345), (255, 285), (225, 255)]),
        (330., vec![(300, 360)]),
    ] {
        let _ = grid.update(
            &mut pointer,
            &canvas::Event::Mouse(mouse::Event::CursorMoved { position: pos(y) }),
            bounds,
            mouse::Cursor::Available(pos(y)),
        );
        for preview in [true, false] {
            assert_eq!(
                grid.plan(
                    pointer.drag.as_ref().unwrap(),
                    bounds.size(),
                    pointer.modifiers,
                    preview,
                    &mut None
                )
                .unwrap()
                .ranges(),
                expected
            );
        }
    }
}

#[test]
fn incremental_cards_match_a_clean_redraw() {
    use iced::{Color, Font, Pixels};
    use iced_graphics::{damage, geometry::Renderer as _, Viewport};
    use iced_tiny_skia::Layer;
    let mut schedule = Schedule::default();
    for (id, start) in [("a", 90), ("b", 120), ("c", DAY + 120), ("d", DAY * 3)] {
        schedule.put(Block::titled(
            id.into(),
            "Review".into(),
            "#347660".into(),
            start,
            start + 180,
        ));
    }
    let mut grid = Grid::new(&schedule, 0, DAY + 240, 15);
    let bounds = Rectangle::with_size(Size::new(720., 480.));
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        grid.display_scale = scale;
        grid.focus = None;
        let size = Size::new(
            (bounds.width * scale) as u32,
            (bounds.height * scale) as u32,
        );
        let viewport = Viewport::with_physical_size(size, grid.display_scale);
        let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
        let mut clean = pixels.clone();
        let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
        let mut previous = Vec::new();
        let mut paint = |grid: &Grid, target: &mut tiny_skia::Pixmap, incremental: bool| {
            let mut renderer = Renderer::new(Font::default(), Pixels(14.));
            for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
                renderer.draw_geometry(layer);
            }
            let regions = if incremental {
                let changes = damage::diff(
                    &previous,
                    renderer.layers(),
                    |l| vec![l.bounds],
                    Layer::damage,
                );
                previous = renderer.layers().to_vec();
                damage::group(changes, bounds)
            } else {
                vec![bounds]
            };
            renderer.draw(
                &mut target.as_mut(),
                &mut mask,
                &viewport,
                &regions,
                Color::BLACK,
            );
        };
        for step in 0..11 {
            let moved = grid.blocks[0].shifted(DAY);
            match step {
                0 => (),
                1 => grid.selected = vec![0],
                2 => grid.selected.push(2),
                3 => grid.drag_preview(Some(DropPlan::Transfer(Transfer::Move, vec![moved]))),
                4 => grid.drag_preview(Some(DropPlan::Transfer(
                    Transfer::Copy,
                    vec![moved, grid.blocks[1].shifted(DAY)],
                ))),
                5 => grid.drag_preview(Some(DropPlan::Resize(0, 90, 420))),
                6 => grid.drag_preview(None),
                7 => grid.preview(vec![moved], false),
                8 => grid.preview(vec![], false),
                9 => grid.drag_preview(Some(DropPlan::Transfer(
                    Transfer::Push,
                    vec![moved, grid.blocks[2].shifted(150)],
                ))),
                _ => {
                    grid.drag_preview(None);
                    grid.selected.clear();
                    grid.focus = Some(1);
                }
            }
            paint(&grid, &mut pixels, true);
            let mut expected = schedule.clone();
            if step == 9 {
                // A push must look like the final schedule, with only the
                // grabbed card selected. The other cards get no preview border.
                for block in &grid.ghosts {
                    expected.put(block.clone());
                }
            }
            let mut cold = Grid::new(&expected, 0, grid.now, 15);
            cold.display_scale = grid.display_scale;
            cold.selected.clone_from(&grid.selected);
            cold.focus = grid.focus;
            if step == 9 {
                cold.selected = vec![cold
                    .blocks
                    .iter()
                    .position(|b| b.id == grid.ghosts[0].id)
                    .unwrap()];
            } else {
                cold.set_preview(grid.ghosts.clone(), grid.moving, grid.preview_kind.clone());
            }
            paint(&cold, &mut clean, false);
            if let Some(i) = pixels
                .data()
                .iter()
                .zip(clean.data())
                .position(|(x, y)| x != y)
            {
                let width = size.width as usize;
                panic!(
                    "repaint mismatch at {scale}x step {step}, x={}, y={}",
                    i / 4 % width,
                    i / 4 / width
                );
            }
        }
    }
}

#[test]
fn hidden_link_click_is_distinct_from_copy_drag() {
    use iced::widget::canvas::Program;
    let mut data = Schedule::default();
    let mut b = Block::titled("x".into(), "Lab".into(), "#347660".into(), 0, 600);
    b.profile.description = Some("Read https://one.example/path then https://two.example".into());
    data.put(b);
    let mut grid = Grid::new(&data, 0, -1, 15);
    grid.descriptions = false;
    let bounds = Rectangle::with_size(Size::new(755., 720.));
    let run = |drag: bool| {
        let mut state = Pointer {
            modifiers: keyboard::Modifiers::CTRL,
            ..Default::default()
        };
        let start = Point::new(grid.gutter() + 20., 60.);
        let end = if drag {
            Point::new(start.x, 110.)
        } else {
            start
        };
        let mut event = |e, p| {
            grid.update(
                &mut state,
                &canvas::Event::Mouse(e),
                bounds,
                mouse::Cursor::Available(p),
            )
            .and_then(|a| a.into_inner().0)
        };
        event(mouse::Event::ButtonPressed(mouse::Button::Left), start);
        event(mouse::Event::CursorMoved { position: end }, end);
        event(mouse::Event::ButtonReleased(mouse::Button::Left), end)
    };
    assert!(
        matches!(run(false),Some(Message::Link(url)) if url.as_str()=="https://one.example/path")
    );
    assert!(matches!(
        run(true),
        Some(Message::Drop(DropPlan::Transfer(Transfer::Copy, _)))
    ));
}
#[test]
fn elapsed_only_in_actual_week_after_last_segment() {
    let b = Block::titled(
        "night".into(),
        "Study".into(),
        "#347660".into(),
        DAY - 30,
        DAY + 30,
    );
    let mut grid = Grid::new(&Schedule::default(), 0, DAY + 29, 15);
    grid.dim_past = true;
    assert!(!grid.elapsed(&b));
    grid.now += 1;
    assert!(grid.elapsed(&b));
    grid.now = WEEK;
    assert!(!grid.elapsed(&b));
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
                if size.width == 1512. && gap == 42 {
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
                assert_eq!(layers(app), 1);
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
        // Canvas, optional reaction and two layers for the hovered note.
        let long = "Review project deliverables";
        assert_eq!(layers(long, 60, true, 1152., false), 1);
        assert_eq!(layers(long, 180, true, 1152., false), 2);
        assert_eq!(layers("Lab", 60, true, 1152., true), 4);
        assert_eq!(layers("Lab", 60, true, 670., true), 3);
        assert_eq!(layers("Lab", 60, false, 670., true), 4);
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
        for (offset, count, note) in [(75, 2, true), (150, 3, true), (135, 1, true), (0, 2, false)]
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
    use iced::{widget::canvas::Program, Color, Event, Font, Pixels};
    use iced_core::renderer::Headless;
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
        assert_eq!(iced_core::widget::Tree::new(&view).children.len(), 1);
        assert_eq!(app.grid.note_hits.borrow().len(), 84);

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
    });
}

#[test]
fn break_preview_detaches_only_the_target_heading_even_without_ghosts() {
    crate::workflows::with_app(|a| {
        let mut b = Block::titled("a".into(), "Lab".into(), "#347660".into(), 480, 540);
        b.profile.series_id = Some("daily".into());
        let mut other = b.clone();
        other.profile.series_id = Some("weekly".into());
        a.grid.blocks = vec![b.clone(), other.clone()];
        let _ = a.update(Message::Panel(crate::Panel::Suggestions));
        assert!(a.grid.heading(&b, 180.).1);
        let _ = a.update(Message::PreviewBreak(Some("daily".into())));
        assert!(a.grid.ghosts.is_empty());
        assert!(!a.grid.heading(&b, 180.).1);
        assert!(a.grid.heading(&other, 180.).1);
        let _ = a.update(Message::PreviewBreak(None));
        assert!(a.grid.heading(&b, 180.).1);
    });
}

#[test]
fn short_card_resize_marks_match_at_fractional_scales() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut schedule = Schedule::default();
    let mut card = Block::titled("test".into(), "Lab".into(), "#347660".into(), 480, 540);
    card.profile.note = Some("Meet by front desk for sign in and badges".into());
    schedule.put(card);
    let mut grid = Grid::new(&schedule, 0, -1, 15);
    for height in [900., 907., 913., 921., 930., 944.] {
        let bounds = Rectangle::with_size(Size::new(1152., height));
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            grid.display_scale = scale;
            let rect = grid.layout.get(&grid, bounds.size())[0].1;
            let size = Size::new(
                (bounds.width * scale) as u32,
                (bounds.height * scale) as u32,
            );
            let paint = |cursor| {
                let mut renderer = iced::Renderer::new(Font::default(), Pixels(14.));
                for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, cursor) {
                    renderer.draw_geometry(layer);
                }
                renderer.screenshot(size, scale, Color::BLACK)
            };
            let base = paint(None);
            let hovered = paint(Some(rect.center()));
            let span = |y: f32| {
                let mut widths = Vec::new();
                for row in (y * scale).floor() as usize..((y + 6.) * scale).ceil() as usize {
                    let changed = (((rect.center_x() - 20.) * scale) as usize
                        ..((rect.center_x() + 20.) * scale) as usize)
                        .filter(|x| {
                            let k = (row * size.width as usize + x) * 4;
                            if base[k] > 130 {
                                assert_eq!(
                                    base[k], hovered[k],
                                    "handle painted over note at {scale}x"
                                );
                            }
                            base[k] != hovered[k]
                        })
                        .count();
                    if changed > 0 {
                        widths.push(changed);
                    }
                }
                widths
            };
            let top = span(rect.y);
            assert!(!top.is_empty());
            assert_eq!(
                top,
                span(rect.y + rect.height - 6.),
                "uneven marks at {scale}"
            );
        }
    }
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
        grid.cue =
            super::wiggle::Cue::new(start).advance(start + std::time::Duration::from_millis(250));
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
                    grid.cue = super::wiggle::Cue::new(start)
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
        let note = super::corner::compact_note(&app.grid, &boxes, 0, size, false)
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
fn overlapping_cards_paint_thin_black_outline() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut schedule = Schedule::default();
    let start = 480;
    schedule.put(Block::titled(
        "a".into(),
        "Back".into(),
        "#b4632e".into(),
        start,
        start + 180,
    ));
    schedule.put(Block::titled(
        "b".into(),
        "Front".into(),
        "#b4632e".into(),
        start + 15,
        start + 195,
    ));
    schedule.put(Block::titled(
        "solo".into(),
        "Solo".into(),
        "#b4632e".into(),
        DAY + start,
        DAY + start + 180,
    ));
    let grid = Grid::new(&schedule, 0, -1, 15);
    let size = Size::new(755., 720.);
    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
    for layer in grid.paint(
        &Pointer::default(),
        &renderer,
        Rectangle::with_size(size),
        true,
        None,
    ) {
        renderer.draw_geometry(layer);
    }
    let image = renderer.screenshot(Size::new(755, 720), 1., Color::BLACK);
    let boxes = grid.layout.get(&grid, size);
    let front = boxes
        .iter()
        .find(|(i, _, _)| grid.blocks[*i].id == "b")
        .unwrap()
        .1;
    let solo = boxes
        .iter()
        .find(|(i, _, _)| grid.blocks[*i].id == "solo")
        .unwrap()
        .1;
    let mid_y = (front.y + front.height * 0.5) as usize;
    let front_edge = &image[(mid_y * 755 + front.x.round() as usize) * 4..][..3];
    let solo_edge = &image[(mid_y * 755 + solo.x.round() as usize) * 4..][..3];
    // Overlapping front card has a muted gray outline on its left edge instead of pure accent or harsh black.
    assert!(
        front_edge[0] + 20 < solo_edge[0] && front_edge[0] > 35,
        "expected muted gray outline on overlapping card edge: front={front_edge:?} solo={solo_edge:?}"
    );
}

#[test]
fn display_defaults_keep_even_hours_and_hide_notes_and_dimming() {
    let mut schedule = Schedule::default();
    schedule.put(Block::titled(
        "id".into(),
        "Read".into(),
        "#347660".into(),
        480,
        600,
    ));
    let mut grid = Grid::new(&schedule, 0, 720, 15);
    assert!(!grid.notes && !grid.dim_past);
    let mut data = Workspace {
        schedule,
        preferences: serde_json::json!({"activeRange":2., "blockNotes":true, "dimPastBlocks":true}),
    };
    grid.configure(&data, 0);
    assert!(grid.notes && grid.dim_past);
    assert!((1..24).any(|h| grid.scale.fraction_at(h * 60) != h as f64 / 24.));
    data.preferences = serde_json::json!({});
    grid.configure(&data, 0);
    assert!(!grid.notes && !grid.dim_past);
    for h in 1..24 {
        assert_eq!(grid.scale.fraction_at(h * 60), h as f64 / 24.);
    }
}

#[test]
fn display_preferences_are_independent_and_preserve_block_data() {
    let mut grid = Grid::new(&Schedule::default(), 0, 180, 15);
    let mut b = Block::titled("demo".into(), "Study".into(), "#347660".into(), 0, 120);
    b.profile.icon = Some("📘".into());
    b.profile.note = Some("Chapter 2".into());
    b.profile.reaction = Some("👍".into());
    for bits in 0..16 {
        let (icons, notes, reactions, dim) =
            (bits & 1 != 0, bits & 2 != 0, bits & 4 != 0, bits & 8 != 0);
        let data = Workspace {
            schedule: Schedule::default(),
            preferences: serde_json::json!({"blockIcons":icons,"blockNotes":notes,"blockReactions":reactions,"dimPastBlocks":dim}),
        };
        grid.configure(&data, 0);
        assert_eq!(grid.heading(&b, 200.).0.is_some(), icons);
        assert_eq!(!grid.note(&b).is_empty(), notes);
        assert_eq!(grid.reaction(&b).is_some(), reactions);
        assert_eq!(
            grid.description_end(&b, 80.),
            if reactions { 62. } else { 78. }
        );
        assert_eq!(grid.elapsed(&b), dim);
    }
    assert_eq!(grid.note(&b), "Chapter 2");
    assert_eq!(grid.reaction(&b), Some("👍"));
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
                let note = super::corner::compact_note(&app.grid, &boxes, 0, size, false)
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
fn scrolled_card_icon_is_suppressed_behind_higher_card() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut schedule = Schedule::default();
    let mut back = Block::titled("back".into(), "Study".into(), "#1e3a3a".into(), 0, 1200);
    back.profile.icon = Some("😣".into());
    schedule.put(back);
    schedule.put(Block::titled(
        "front".into(),
        "".into(),
        "#336699".into(),
        600,
        900,
    ));
    let mut grid = Grid::new(&schedule, 0, -1, 15);
    let bounds = Rectangle::with_size(Size::new(900., 640.));
    grid.viewport = grid.viewport.wheel(
        mouse::ScrollDelta::Lines { x: 0., y: 20. },
        0.5,
        bounds.height,
        true,
    );
    grid.viewport = grid.viewport.wheel(
        mouse::ScrollDelta::Lines { x: 0., y: -15. },
        0.5,
        bounds.height,
        false,
    );
    assert!(grid.viewport.offset(bounds.height) > 100.);

    let mut renderer = Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
    for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
        renderer.draw_geometry(layer);
    }
    let image = renderer.screenshot(Size::new(900, 640), 1., Color::BLACK);
    let orange = image
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|p| p[0] > 180 && p[1] > 110 && p[2] < 110)
        .count();
    assert_eq!(
        orange, 0,
        "scrolled rear icon covered at viewport top must not bleed through higher card"
    );
}

#[test]
fn marquee_guide_and_handles_leave_no_trails_at_fractional_dpi() {
    use iced::widget::canvas::Program;
    use iced::{Color, Font, Pixels};
    use iced_graphics::{damage, geometry::Renderer as _, Viewport};
    use iced_tiny_skia::Layer;

    let mut schedule = Schedule::default();
    schedule.put(Block::titled(
        "a".into(),
        "Block".into(),
        "#347660".into(),
        240,
        480,
    ));
    let mut grid = Grid::new(&schedule, 0, -1, 15);
    let bounds = Rectangle::with_size(Size::new(640., 480.));
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        grid.display_scale = scale;
        let size = Size::new((640. * scale) as u32, (480. * scale) as u32);
        let viewport = Viewport::with_physical_size(size, scale);
        let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
        let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
        let mut previous = Vec::new();
        let mut original = Vec::new();
        let mut pointer = Pointer::default();

        let boxes = grid.layout.get(&grid, bounds.size());
        let card = boxes[0].1;
        drop(boxes);
        let on_card = Some(Point::new(
            card.x + card.width * 0.5,
            card.y + card.height * 0.5,
        ));

        let mut settled = Vec::new();
        for step in 0..=14 {
            let mut renderer = Renderer::new(Font::default(), Pixels(14.));
            let cursor = match step {
                1..=3 => {
                    if step == 1 {
                        let _ = grid.update(
                            &mut pointer,
                            &canvas::Event::Mouse(mouse::Event::ButtonPressed(
                                mouse::Button::Right,
                            )),
                            bounds,
                            mouse::Cursor::Available(Point::new(150., 80.)),
                        );
                    }
                    if let Some(d) = &mut pointer.drag {
                        d.current = match step {
                            1 => Point::new(150., 80.),
                            2 => Point::new(420., 340.),
                            _ => Point::new(220., 160.),
                        };
                    }
                    None
                }
                4 => {
                    pointer.drag = None;
                    let _ = grid.update(
                        &mut pointer,
                        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                        bounds,
                        mouse::Cursor::Available(Point::new(220., 80.)),
                    );
                    if let Some(d) = &mut pointer.drag {
                        d.current = Point::new(220., 320.);
                    }
                    None
                }
                5 => {
                    if let Some(d) = &mut pointer.drag {
                        d.current = Point::new(220., 180.);
                    }
                    None
                }
                6 => {
                    pointer.drag = None;
                    None
                }
                7..=10 => on_card,
                11..=14 => None,
                _ => None,
            };
            for layer in grid.paint(&pointer, &renderer, bounds, true, cursor) {
                renderer.draw_geometry(layer);
            }
            let changes = damage::diff(
                &previous,
                renderer.layers(),
                |l| vec![l.bounds],
                Layer::damage,
            );
            previous = renderer.layers().to_vec();
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &damage::group(changes, bounds),
                Color::BLACK,
            );
            if step == 0 {
                original = pixels.data().to_vec();
            } else if step == 13 {
                settled = pixels.data().to_vec();
            } else if matches!(step, 6 | 14) {
                if !pixels
                    .data()
                    .iter()
                    .zip(&original)
                    .all(|(a, b)| a.abs_diff(*b) <= 1)
                {
                    let diffs: Vec<_> = pixels
                        .data()
                        .as_chunks::<4>()
                        .0
                        .iter()
                        .zip(original.as_chunks::<4>().0)
                        .enumerate()
                        .filter(|(_, (a, b))| {
                            a.iter().zip(b.iter()).any(|(x, y)| x.abs_diff(*y) > 1)
                        })
                        .take(8)
                        .map(|(i, (a, b))| (i % size.width as usize, i / size.width as usize, a, b))
                        .collect();
                    panic!(
                        "stray pixels left after marquee/guide/handle at step {step}, scale {scale}x: {diffs:?}"
                    );
                }
                if step == 14 {
                    assert!(
                        pixels.data() == settled,
                        "partial repaint accumulated at {scale}x"
                    );
                }
            }
        }
    }
}

mod drag_and_resize;
mod links_and_notes;
mod overlap_and_zoom;
