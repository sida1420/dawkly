use super::*;

#[test]
fn mid_drag_ctrl_alt_resize_grips_and_create_drag_follow_rules() {
    let mut s = Schedule::default();
    s.put(Block::titled(
        "a".into(),
        "A".into(),
        "#347660".into(),
        120,
        240,
    ));
    s.put(Block::titled(
        "b".into(),
        "B".into(),
        "#347660".into(),
        300,
        360,
    ));
    s.put(Block::titled(
        "tiny".into(),
        "T".into(),
        "#347660".into(),
        DAY + 60,
        DAY + 75,
    ));
    let mut grid = Grid::new(&s, 0, -1, 15);
    let bounds = Rectangle::with_size(Size::new(755., 720.));
    let size = bounds.size();
    let boxes = grid.layout.get(&grid, size).clone();
    let rect_a = boxes[0].1;
    let rect_tiny = boxes[2].1;

    assert_mid_drag_modifier_switches(&grid, bounds, rect_a);
    assert_resize_grip_thresholds(&mut grid, bounds, rect_a, rect_tiny);
    assert_create_drag_and_gutter_abort(&grid, bounds);
    assert_vertical_edge_autoscroll(&mut grid, size);
}

fn assert_mid_drag_modifier_switches(grid: &Grid, bounds: Rectangle, rect_a: Rectangle) {
    use iced::widget::canvas::Program;
    // 1. Mid-drag Ctrl switches Move <-> Copy live and at release; Alt toggles Push (DEC-UI-03).
    let mut pointer = Pointer::default();
    let start = Point::new(rect_a.x + 20., rect_a.y + rect_a.height * 0.5);
    let moved = Point::new(rect_a.x + 20., rect_a.y + rect_a.height * 0.5 + 30.);
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(start),
    ));
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::CursorMoved { position: moved }),
        bounds,
        mouse::Cursor::Available(moved),
    ));
    let Some(drag) = pointer.drag.as_ref() else {
        panic!("expected active drag");
    };
    assert_eq!(drag.intent, Some(Transfer::Move));
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
        bounds,
        mouse::Cursor::Available(moved),
    ));
    let Some(drag) = pointer.drag.as_ref() else {
        panic!("expected active drag");
    };
    assert_eq!(drag.intent, Some(Transfer::Copy));
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::ALT)),
        bounds,
        mouse::Cursor::Available(moved),
    ));
    let Some(drag) = pointer.drag.as_ref() else {
        panic!("expected active drag");
    };
    assert_eq!(drag.intent, Some(Transfer::Push));
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
        bounds,
        mouse::Cursor::Available(moved),
    ));
    let action = grid
        .update(
            &mut pointer,
            &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(moved),
        )
        .and_then(|a| a.into_inner().0);
    assert!(matches!(
        action,
        Some(Message::Drop(DropPlan::Transfer(Transfer::Copy, _)))
    ));
}

fn assert_resize_grip_thresholds(
    grid: &mut Grid,
    bounds: Rectangle,
    rect_a: Rectangle,
    rect_tiny: Rectangle,
) {
    use iced::widget::canvas::Program;
    // 2. Resize grip threshold (<18px tiny card falls back to Mode::Move; multi-select locks resize).
    let mut pointer = Pointer::default();
    let tiny_edge = rect_tiny.center();
    assert!(rect_tiny.height < 18.);
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(tiny_edge),
    ));
    let Some(drag) = pointer.drag.take() else {
        panic!("expected drag on tiny card");
    };
    assert_eq!(drag.mode, Mode::Move);

    let a_bottom = Point::new(rect_a.x + 20., rect_a.y + rect_a.height - 2.);
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(a_bottom),
    ));
    let Some(drag) = pointer.drag.take() else {
        panic!("expected resize drag on bottom edge");
    };
    assert_eq!(drag.mode, Mode::End);

    grid.selected = vec![0, 1];
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(a_bottom),
    ));
    let Some(drag) = pointer.drag.take() else {
        panic!("expected move drag on multi-select");
    };
    assert_eq!(drag.mode, Mode::Move);
}

fn assert_create_drag_and_gutter_abort(grid: &Grid, bounds: Rectangle) {
    use iced::widget::canvas::Program;
    // 3. Backwards & multi-day Create drag, plus releasing in gutter aborts.
    let mut pointer = Pointer::default();
    let c_start = Point::new(grid.gutter() + 250., 300.);
    let c_back = Point::new(grid.gutter() + 120., 180.);
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(c_start),
    ));
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::CursorMoved { position: c_back }),
        bounds,
        mouse::Cursor::Available(c_back),
    ));
    let create_act = grid
        .update(
            &mut pointer,
            &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(c_back),
        )
        .and_then(|a| a.into_inner().0);
    assert!(matches!(create_act, Some(Message::Drop(DropPlan::Create(a, b))) if b - a > DAY));

    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(c_start),
    ));
    drop(grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::CursorMoved {
            position: Point::new(10., 200.),
        }),
        bounds,
        mouse::Cursor::Available(Point::new(10., 200.)),
    ));
    let abort_act = grid
        .update(
            &mut pointer,
            &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(10., 200.)),
        )
        .and_then(|a| a.into_inner().0);
    assert!(matches!(abort_act, Some(Message::AbortGesture)));
}

fn assert_vertical_edge_autoscroll(grid: &mut Grid, size: Size) {
    // 4. Vertical edge auto-scroll pauses under Shift and publishes an upward View otherwise.
    grid.restore_view((2., 720));
    let top_before = grid.viewport.offset(size.height);
    let mut drag = Drag {
        week: 0,
        generation: grid.generation,
        edges: Default::default(),
        intent: None,
        vertical: std::cmp::Ordering::Equal,
        contact: None,
        origin: Point::new(150., 200.),
        current: Point::new(150., 5.),
        mode: Mode::Move,
        hit: Some(0),
    };
    let t0 = iced::time::Instant::now();
    assert!(grid
        .watch_edges(&mut drag, size, t0, keyboard::Modifiers::SHIFT)
        .is_none());
    let Some(Message::View(scrolled)) = grid
        .watch_edges(&mut drag, size, t0, keyboard::Modifiers::empty())
        .and_then(|a| a.into_inner().0)
    else {
        panic!("expected Message::View on vertical edge auto-scroll");
    };
    assert!(scrolled.offset(size.height) < top_before);
}
