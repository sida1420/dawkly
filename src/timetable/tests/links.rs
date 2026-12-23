use super::*;

#[test]
fn hidden_rows_do_not_steal_activity_clicks() {
    let s = demo_schedule();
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
