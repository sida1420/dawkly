use super::*;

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
