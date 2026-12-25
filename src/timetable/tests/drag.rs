use super::*;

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

fn render_drag_snapshot(g: &Grid) -> Vec<u8> {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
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
}

fn assert_three_card_fade(grid: &mut Grid) {
    grid.blocks[1] = grid.blocks[1].shifted(-180);
    grid.clear_render_data();
    let boxes = grid.layout.get(grid, Size::new(755., 720.));
    let [(rear, _, _), (middle, mid, _), (front, top, _)] = boxes[..] else {
        panic!("expected three cards")
    };
    drop(boxes);
    grid.blocks[rear].color = "#ff0000".into();
    grid.blocks[middle].color = "#00ff00".into();
    grid.blocks[front].color = "#0000ff".into();
    let sample_pair = |g: &Grid| {
        let image = render_drag_snapshot(g);
        [mid.x + (top.x - mid.x) / 2., top.x + top.width / 2.]
            .map(|x| image[4 * (755 * 78 + x as usize) + 1])
    };
    grid.selected.clear();
    let [solid, covered] = sample_pair(grid);
    grid.selected = vec![middle];
    let [selected, through] = sample_pair(grid);
    assert_eq!(selected, solid);
    assert!(through > covered);
    grid.selected.clear();
    grid.focus = Some(middle);
    assert_eq!(sample_pair(grid), [solid, through]);
}

#[test]
fn dragging_another_card_replaces_the_old_highlight_until_cancel() {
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
    let plain = render_drag_snapshot(&grid);
    grid.selected = vec![0, 1];
    grid.focus = Some(1);
    let selected = render_drag_snapshot(&grid);
    let rows = 755 * 4 * 190;
    assert!(plain[..rows] != selected[..rows]);
    for plan in [
        DropPlan::Transfer(Transfer::Move, vec![grid.blocks[2].shifted(30)]),
        DropPlan::Resize(2, 420, 600),
    ] {
        grid.drag_preview(Some(plan));
        assert!(
            render_drag_snapshot(&grid)[..rows] == plain[..rows],
            "old highlight painted during drag"
        );
        grid.drag_preview(None);
        assert!(render_drag_snapshot(&grid) == selected);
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
        render_drag_snapshot(grid)[offset]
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

    assert_three_card_fade(&mut grid);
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
