use super::*;

#[test]
fn tagged_links_match_hits_and_underline_titles() {
    use iced::{Color, Font, Pixels};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    let raw_desc =
        "Web <web Docs>http://127.0.0.1:8080<web>\nFile <file Report>C:\\My Docs\\report.pdf<file>";
    let (shown, _) = crate::platform::links::display(raw_desc);
    assert_eq!(shown, "Web Docs\nFile Report");
    let mut s = Schedule::default();
    let mut b = Block::titled("u".into(), "Docs".into(), "#1b4332".into(), 60, 480);
    b.profile.description = Some(raw_desc.into());
    s.put(b);
    let mut grid = Grid::new(&s, 0, -1, 15);
    grid.descriptions = true;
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
                if hit.url.as_str() == "http://127.0.0.1:8080/" {
                    web_hit = Some(hit);
                } else if hit.url.scheme() == "file" {
                    file_hit = Some(hit);
                }
            }
        }
    }
    assert!(web_hit.is_some(), "expected web link hit");
    assert!(file_hit.is_some(), "expected file link hit");
    assert!(crate::editor::linked_text(
        raw_desc,
        None,
        Color::WHITE,
        14,
        iced::widget::text::LineHeight::default(),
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

#[test]
fn unclosed_tag_prefix_keeps_following_tagged_link_stripped_and_clickable_on_card() {
    use iced::{Color, Font, Pixels};
    use iced_graphics::geometry::Renderer as _;

    let raw_desc = "<web foo> and <web Docs>https://example.com<web>\n<file foo> and <file Plan>C:\\plan.md<file>";
    let (shown, mapped) = crate::platform::links::display(raw_desc);
    assert_eq!(shown, "<web foo> and Docs\n<file foo> and Plan");
    assert_eq!(mapped.len(), 2);

    let mut s = Schedule::default();
    let mut b = Block::titled("u".into(), "Docs".into(), "#1b4332".into(), 60, 480);
    b.profile.description = Some(raw_desc.into());
    s.put(b);
    let mut grid = Grid::new(&s, 0, -1, 15);
    grid.descriptions = true;

    let bounds = Rectangle::with_size(Size::new(980., 720.));
    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
    for layer in grid.paint(&Pointer::default(), &renderer, bounds, true, None) {
        renderer.draw_geometry(layer);
    }
    let card = grid.layout.get(&grid, bounds.size())[0].1;
    let mut web_hit: Option<crate::timetable::LinkHit> = None;
    let mut file_hit: Option<crate::timetable::LinkHit> = None;
    let mut urls = Vec::new();
    for y in (card.y as usize + 20)..(card.y as usize + 120) {
        for x in (card.x as usize + 5)..(card.x as usize + card.width as usize - 5) {
            if let Some(hit) = grid
                .paint_cache
                .link_hit_at(0, Point::new(x as f32, y as f32))
            {
                assert_eq!(hit.card, 0);
                if !urls.contains(&hit.url) {
                    urls.push(hit.url.clone());
                }
                if hit.url.as_str() == "https://example.com/" {
                    web_hit = Some(hit);
                } else if hit.url.scheme() == "file" && hit.url.path().ends_with("/plan.md") {
                    file_hit = Some(hit);
                }
            }
        }
    }

    assert_eq!(urls.len(), 2, "expected only the two valid tagged links");
    let web_hit = web_hit.expect("expected web LinkHit after unclosed <web foo>");
    let file_hit = file_hit.expect("expected file LinkHit after unclosed <file foo>");
    assert!(web_hit.area.y < file_hit.area.y);
    assert!(
        web_hit.area.x > card.x + 40.,
        "hit area should sit on 'Docs', not on '<web foo>': {:?}",
        web_hit.area
    );
    assert!(
        file_hit.area.x > card.x + 40.,
        "hit area should sit on 'Plan', not on '<file foo>': {:?}",
        file_hit.area
    );
    assert!(crate::editor::linked_text(
        raw_desc,
        None,
        Color::WHITE,
        14,
        iced::widget::text::LineHeight::default(),
    )
    .is_some());
}
