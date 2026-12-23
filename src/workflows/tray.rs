use super::*;

#[test]
fn tray_mute_duration_is_a_dismissible_child() {
    with_app(|a| {
        let popup = iced::window::Id::unique();
        a.popup = Some(popup);
        for left in [true, false] {
            a.popup_anchor.1 = left;
            send(a, key(Named::Home));
            send(a, key(Named::Tab));
            assert_eq!(a.tray_focus, Some(1));
            send(
                a,
                key(if left {
                    Named::ArrowRight
                } else {
                    Named::ArrowDown
                }),
            );
            assert_eq!(a.tray_focus, Some(0));
            send(a, key(Named::ArrowUp));
            assert_eq!(a.tray_focus, Some(2));
            send(a, key(Named::ArrowDown));
            assert_eq!(a.tray_focus, Some(0));
            send(a, key(Named::ArrowLeft));
            assert_eq!(a.tray_focus, Some(1));
            send(a, key(Named::Enter));
            assert!(a.mute_menu);
            assert_eq!(a.popup, Some(popup));
            let _ = a.view(popup);
            send(a, key(Named::Escape));
            assert!(!a.mute_menu);
            assert_eq!(a.popup, Some(popup));
        }
        send(a, key(Named::Escape));
        assert!(a.popup.is_none());
    });
}

#[test]
fn tray_keeps_quit_visible_with_or_without_status() {
    use iced::{Color, Pixels, Size};
    use iced_core::renderer::Headless;
    with_app(|a| {
        let popup = window::Id::unique();
        a.popup = Some(popup);
        a.grid.now = a
            .session
            .data
            .schedule
            .blocks
            .iter()
            .map(|b| b.start)
            .min()
            .unwrap();
        let t = a.grid.now;
        let first = a.session.data.schedule.blocks[0].clone();
        a.session.data.schedule.blocks = (0..5)
            .map(|i| {
                let mut b = first.clone();
                b.id = i.to_string();
                b.color = "#e43077".into();
                b.start = if i < 2 {
                    t
                } else {
                    t + 3 * dawkly_core::calendar::DAY
                };
                b.end = b.start + 60;
                b
            })
            .collect();
        let all = a.session.data.schedule.blocks.clone();
        for (range, height) in [(0..0, 103.), (0..2, 128.), (2..5, 136.), (0..5, 161.)] {
            let has_next = range.end > 2;
            a.session.data.schedule.blocks = all[range].to_vec();
            assert_eq!(a.tray_height(), height);
            for (label, open, left) in [
                ("main", false, false),
                ("left", true, true),
                ("right", true, false),
            ] {
                a.mute_menu = open;
                a.popup_anchor.1 = left;
                let mut size = iced::Size::new(platform::TRAY_WIDTH, a.tray_height());
                if open {
                    size.width += platform::MUTE_WIDTH;
                }
                let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
                let mut ui = iced_runtime::UserInterface::build(
                    a.view(popup),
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
                    iced::mouse::Cursor::Unavailable,
                );
                let size = Size::new(size.width as u32, size.height as u32);
                let image = renderer.screenshot(size, 1., Color::BLACK);
                let offset = if left {
                    platform::MUTE_WIDTH as usize
                } else {
                    0
                };
                // Current starts exactly at t, so only Next has an activity-colored mark.
                let mut swatch_pixels = 0;
                for pixel in image
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter_map(|(i, p)| (p[..3] == [0xe4, 0x30, 0x77]).then_some(i))
                {
                    let x = pixel % size.width as usize;
                    assert!(
                        x > offset + 30 && x < offset + 65,
                        "unexpected tray marker at {x}"
                    );
                    swatch_pixels += 1;
                }
                if has_next {
                    assert!(
                        (64..100).contains(&swatch_pixels),
                        "swatch pixels {swatch_pixels}"
                    );
                } else {
                    assert_eq!(swatch_pixels, 0);
                }
                let has_label = |y: usize| {
                    (offset + 11..offset + 46)
                        .any(|x| image[(y * size.width as usize + x) * 4] > 110)
                };
                let h = size.height as usize;
                if open {
                    let x = if left { 12 } else { size.width as usize - 136 };
                    for index in 0..3 {
                        let top = h - platform::tray::FLYOUT_HEIGHT as usize
                            + 4
                            + index * platform::tray::ACTION_HEIGHT as usize;
                        assert!(
                            (top..top + 29)
                                .filter(|y| (x..x + 45)
                                    .any(|xx| image[(y * size.width as usize + xx) * 4] > 110))
                                .count()
                                >= 7,
                            "missing mute option {index}, left={left}"
                        );
                    }
                }
                assert!(
                    (h - 26..h - 4).filter(|&y| has_label(y)).count() >= 7,
                    "{label}"
                );
                assert!(!(h - 3..h).any(has_label), "{label} clipped");
            }
        }
    });
}
