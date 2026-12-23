use super::*;

#[test]
fn compact_links_wrap_placeholders_match_hits_and_underline_titles() {
    use iced::{mouse, widget::canvas::Program, Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let raw_desc = "Web http://127.0.0.1:8080\nFile C:\\Docs\\report.pdf";
    let mut s = Schedule::default();
    let mut b = Block::titled("u".into(), "Docs".into(), "#1b4332".into(), 60, 480);
    b.profile.description = Some(raw_desc.into());
    s.put(b);
    let mut grid = Grid::new(&s, 0, -1, 15);
    grid.descriptions = true;
    grid.compact_links = true;
    let bounds = Rectangle::with_size(Size::new(755., 720.));
    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
    for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
        renderer.draw_geometry(layer);
    }
    let card = grid.layout.get(&grid, bounds.size())[0].1;
    let mut web_hit = None;
    let mut file_hit = None;
    for y in (card.y as usize + 20)..(card.y as usize + 120) {
        for x in (card.x as usize + 5)..(card.x as usize + card.width as usize - 5) {
            if let Some(hit) = grid
                .paint_cache
                .link_hit_at(0, Point::new(x as f32, y as f32))
            {
                if hit.raw == "http://127.0.0.1:8080" {
                    web_hit = Some(hit);
                } else if hit.raw == r"C:\Docs\report.pdf" {
                    file_hit = Some(hit);
                }
            }
        }
    }
    let web_hit = web_hit.expect("web link hit");
    let file_hit = file_hit.expect("file link hit");
    let compact = crate::editor::compact_link_text(raw_desc);
    assert_eq!(compact, "Web <web>...<web>\nFile <file>...<file>");
    assert!(!compact.contains('[') && !compact.contains(']'));
    let mut ptr = Pointer::default();
    let hover_pt = Point::new(web_hit.area.center_x(), web_hit.area.center_y());
    let hover_msg = grid
        .update(
            &mut ptr,
            &canvas::Event::Mouse(mouse::Event::CursorMoved { position: hover_pt }),
            bounds,
            mouse::Cursor::Available(hover_pt),
        )
        .and_then(|a| a.into_inner().0);
    assert!(
        matches!(hover_msg, Some(Message::LinkHover(Some(h))) if h.raw == "http://127.0.0.1:8080")
    );
    grid.hovered_link = Some(web_hit.clone());
    // WheelScrolled when viewport is clamped clears hovered_link cleanly.
    let wheel_msg = grid
        .update(
            &mut ptr,
            &canvas::Event::Mouse(mouse::Event::WheelScrolled {
                delta: mouse::ScrollDelta::Lines { x: 0., y: 1. },
            }),
            bounds,
            mouse::Cursor::Available(hover_pt),
        )
        .and_then(|a| a.into_inner().0);
    assert!(matches!(wheel_msg, Some(Message::LinkHover(None))));
    assert_eq!(file_hit.raw, r"C:\Docs\report.pdf");
    assert!(crate::editor::linked_text(
        raw_desc,
        None,
        Color::WHITE,
        14,
        iced::widget::text::LineHeight::default(),
        false
    )
    .is_some());
    assert!(crate::editor::linked_text(
        raw_desc,
        None,
        Color::WHITE,
        14,
        iced::widget::text::LineHeight::default(),
        true
    )
    .is_some());

    let img = renderer.screenshot(Size::new(755, 720), 1., Color::BLACK);
    let underline_y = (card.y + 4. + 14.).round() as usize;
    let bright = (card.x as usize + 7..card.x as usize + 35)
        .filter(|x| img[(underline_y * 755 + x) * 4] > 180)
        .count();
    assert!(
        bright >= 15,
        "expected title underline pixels, got {bright}"
    );
}

#[test]
fn expanded_hover_note_link_click_dispatches_message_link() {
    use iced::{mouse, Event, Font, Pixels, Point, Size};
    crate::workflows::with_app(|app| {
        app.grid.notes = true;
        app.grid.blocks.truncate(1);
        app.grid.blocks[0].start = app.grid.week + 480;
        app.grid.blocks[0].end = app.grid.blocks[0].start + 180;
        app.grid.blocks[0].profile.note = Some("https://example.org/note".into());
        let corner = Corner(0, app.grid.week);
        app.grid.hot = Some(corner);
        app.grid.corner = Some(corner);
        let size = Size::new(1152., 720.);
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
        let expanded = app
            .grid
            .note_hits
            .borrow()
            .iter()
            .find(|(k, _)| *k == corner)
            .expect("expanded note hit")
            .1;
        let target = Point::new(expanded.x + 24., expanded.y + 12.);
        let mut messages = Vec::new();
        let _ = ui.update(
            &[
                Event::Mouse(mouse::Event::CursorMoved { position: target }),
                Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
            ],
            mouse::Cursor::Available(target),
            &mut renderer,
            &mut iced_core::clipboard::Null,
            &mut messages,
        );
        assert!(
            messages
                .iter()
                .any(|m| matches!(m, Message::Link(u) if u.as_str() == "https://example.org/note")),
            "expected Message::Link from expanded hover note, count={}",
            messages.len()
        );
        assert!(
            !messages
                .iter()
                .any(|m| matches!(m, Message::CornerEdit(..))),
            "link click must not also emit CornerEdit, count={}",
            messages.len()
        );
    });
}
