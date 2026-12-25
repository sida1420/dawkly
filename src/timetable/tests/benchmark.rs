use super::*;

#[test]
#[ignore = "release-only drag timing, run serially"]
fn drag_render_cost() {
    for (copies, days) in [(1, 0), (3, 0), (1, 1), (1, 2), (1, 7)] {
        benchmark_drag_case(copies, days);
    }
}

fn setup_benchmark_schedule(copies: i64) -> (Schedule, i64) {
    let mut schedule = demo_schedule();
    let week = schedule
        .blocks
        .iter()
        .map(|b| b.start)
        .min()
        .unwrap_or_else(|| panic!("demo schedule should not be empty"))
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
    (schedule, week)
}

fn benchmark_drag_case(copies: i64, days: i64) {
    use iced::{Color, Font, Pixels};
    use iced_graphics::{damage, geometry::Renderer as _, Viewport};
    use iced_tiny_skia::Layer;
    use std::io::Write as _;
    use std::time::{Duration, Instant};

    let (schedule, week) = setup_benchmark_schedule(copies);
    let mut grid = Grid::new(&schedule, week, week + DAY + 280, 15);
    let bounds = Rectangle::with_size(Size::new(1120., 700.));
    let scale = 1.25;
    grid.display_scale = scale;
    let size = Size::new(1400, 875);
    let viewport = Viewport::with_physical_size(size, scale);
    let mut pixels = tiny_skia::Pixmap::new(size.width, size.height)
        .unwrap_or_else(|| panic!("failed to create pixmap"));
    let mut mask = tiny_skia::Mask::new(size.width, size.height)
        .unwrap_or_else(|| panic!("failed to create mask"));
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
    drop(writeln!(
        std::io::stderr(),
        "{} blocks, create days {days}, median {:?}, p90 {:?}, mean prepare {:?}, repaint {:.1}%",
        grid.blocks.len(),
        timings[30],
        timings[54],
        build / 60,
        area * 100. / 60.
    ));
}
