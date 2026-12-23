use super::*;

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
                .then(|| wiggle::Cue::new(start))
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
