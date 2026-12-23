use super::*;

#[test]
fn overlap_rules_give_touching_full_width_and_keep_every_card_clickable() {
    let mut s = Schedule::default();
    for (id, start, end) in [
        ("touch_a", 60, 120),
        ("touch_b", 120, 180),
        ("c1", DAY + 300, DAY + 480),
        ("c2", DAY + 330, DAY + 510),
        ("c3", DAY + 360, DAY + 420),
        ("c4", DAY + 390, DAY + 540),
    ] {
        s.put(Block::titled(
            id.into(),
            id.into(),
            "#347660".into(),
            start,
            end,
        ));
    }
    s.put(Block::titled(
        "solo".into(),
        "solo".into(),
        "#347660".into(),
        2 * DAY + 60,
        2 * DAY + 120,
    ));
    let grid = Grid::new(&s, 0, -1, 15);
    let size = Size::new(755., 720.);
    let boxes = grid.layout.get(&grid, size);
    let solo_w = boxes
        .iter()
        .find(|(i, _, _)| grid.blocks[*i].id == "solo")
        .unwrap()
        .1
        .width;
    for id in ["touch_a", "touch_b"] {
        let r = boxes
            .iter()
            .find(|(i, _, _)| grid.blocks[*i].id == id)
            .unwrap()
            .1;
        assert!(
            (r.width - solo_w).abs() < 0.01,
            "{id} width={} vs solo={solo_w}",
            r.width
        );
    }
    for &(idx, rect, _) in boxes.iter() {
        let hit_found = (0..5).any(|kx| {
            (0..5).any(|ky| {
                let p = Point::new(
                    rect.x + rect.width * (kx as f32 + 0.5) / 5.,
                    rect.y + rect.height * (ky as f32 + 0.5) / 5.,
                );
                grid.hit(Rectangle::with_size(size), p)
                    .is_some_and(|(h, _, _)| h == idx)
            })
        });
        assert!(
            hit_found,
            "card {} ({rect:?}) has no clickable hit",
            grid.blocks[idx].id
        );
    }
    let mut rev = Schedule::default();
    for b in s.blocks.iter().rev().cloned() {
        rev.put(b);
    }
    let rev_grid = Grid::new(&rev, 0, -1, 15);
    let rev_boxes = rev_grid.layout.get(&rev_grid, size);
    for (idx, rect, _) in boxes.iter() {
        let id = &grid.blocks[*idx].id;
        let rev_rect = rev_boxes
            .iter()
            .find(|(i, _, _)| &rev_grid.blocks[*i].id == id)
            .unwrap()
            .1;
        assert!((rect.x - rev_rect.x).abs() < 0.01 && (rect.y - rev_rect.y).abs() < 0.01);
    }
}

#[test]
fn ruler_click_does_not_reset_zoom_and_ctrl_wheel_anchors_zoom() {
    use iced::widget::canvas::Program;
    let mut grid = Grid::new(&Schedule::default(), 0, -1, 15);
    let bounds = Rectangle::with_size(Size::new(755., 720.));
    let mut pointer = Pointer::default();
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Keyboard(keyboard::Event::ModifiersChanged(keyboard::Modifiers::CTRL)),
        bounds,
        mouse::Cursor::Available(Point::new(200., 360.)),
    );
    let action = grid
        .update(
            &mut pointer,
            &canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0., y: 1. },
            }),
            bounds,
            mouse::Cursor::Available(Point::new(200., 360.)),
        )
        .and_then(|a| a.into_inner().0);
    let Some(Message::View(zoomed)) = action else {
        panic!("expected zoom viewport");
    };
    assert!(zoomed.zoom() > 1.);
    grid.viewport = zoomed;

    let ruler_pt = Point::new(grid.gutter() * 0.5, 200.);
    let _ = grid.update(
        &mut pointer,
        &canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        bounds,
        mouse::Cursor::Available(ruler_pt),
    );
    let release_action = grid
        .update(
            &mut pointer,
            &canvas::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            bounds,
            mouse::Cursor::Available(Point::new(ruler_pt.x + 1., ruler_pt.y + 1.)),
        )
        .and_then(|a| a.into_inner().0);
    let Some(Message::EndRuler(kept)) = release_action else {
        panic!("expected EndRuler");
    };
    assert_eq!(kept, zoomed);
}

#[test]
fn midnight_active_range_scales_and_paints_zero_hour_proportionally() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let mut s = Schedule::default();
    s.put(Block::titled(
        "night".into(),
        "Night".into(),
        "#347660".into(),
        22 * 60,
        26 * 60,
    ));
    let mut grid = Grid::new(&s, 0, -1, 15);
    grid.scale = DayScale::for_schedule(&s, 0, 2.);
    assert!(grid.scale.fraction_at(120) > 2. / 24.);
    assert!((grid.scale.fraction_at(120) - (1. - grid.scale.fraction_at(22 * 60))).abs() < 1e-6);
    let bounds = Rectangle::with_size(Size::new(755., 720.));
    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
    for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
        renderer.draw_geometry(layer);
    }
    let img = renderer.screenshot(Size::new(755, 720), 1., Color::BLACK);
    let quiet = crate::style::colors(true).quiet.into_rgba8()[..3].to_vec();
    let has_gutter_ink = |y0: usize, y1: usize| {
        (y0..y1).any(|y| {
            (0..grid.gutter() as usize - 6).any(|x| {
                img[(y * 755 + x) * 4..][..3] != quiet
                    && img[(y * 755 + x) * 4..][..3] != [0, 0, 0]
                    && img[(y * 755 + x) * 4 + 1] > 100
            })
        })
    };
    assert!(has_gutter_ink(0, 18), "00:00 label should paint near top");
}
