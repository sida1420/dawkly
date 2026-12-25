use super::{settings, Editor, Message, Panel};
use iced::{
    widget::{button, row, space, text, text_editor},
    Alignment, Element, Length,
};

pub(super) const ACTION_HEIGHT: f32 = 35.;
pub(super) const MENU_LINE_HEIGHT: f32 = 19.;
pub(super) const MENU_HEIGHT: f32 = 5. * MENU_LINE_HEIGHT;
pub(super) const MENU_LINE: iced::widget::text::LineHeight =
    iced::widget::text::LineHeight::Absolute(iced::Pixels(MENU_LINE_HEIGHT));
pub(super) const MENU_PAD: [u16; 2] = [6, 8];

impl Editor {
    pub(crate) fn description_input(&self, placeholder: &'static str) -> Element<'_, Message> {
        let inline = self.panel == Panel::MenuDescription;
        let has_selection = self.description.selection().is_some_and(|s| !s.is_empty());
        // Let the live draft wrap up to the same line limit as the menu preview.
        crate::text_menu::editor(
            &self.description,
            text_editor(&self.description)
                .id("description")
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .height(if inline {
                    Length::Shrink
                } else {
                    Length::Fixed(90.)
                })
                .max_height(if inline {
                    MENU_HEIGHT + 2. * f32::from(MENU_PAD[0])
                } else {
                    90.
                })
                .size(if inline { 13 } else { 14 })
                .line_height(if inline {
                    MENU_LINE
                } else {
                    iced::widget::text::LineHeight::Absolute(iced::Pixels(20.))
                })
                .padding(if inline { MENU_PAD } else { [5, 5] })
                .style(|theme, status| {
                    let c = crate::style::palette(theme);
                    text_editor::Style {
                        background: c.quiet_surface.into(),
                        border: crate::style::field_border(
                            c,
                            matches!(status, text_editor::Status::Focused { .. }),
                        ),
                        value: c.text,
                        placeholder: c.quiet,
                        ..text_editor::default(theme, status)
                    }
                })
                .placeholder(placeholder)
                .on_action(Message::Description)
                .key_binding(move |k| {
                    if self.panel == Panel::MenuDescription
                        && !k.modifiers.shift()
                        && k.key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                    {
                        return Some(text_editor::Binding::Custom(Message::Panel(Panel::Menu)));
                    }
                    if k.modifiers.control()
                        && k.key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                    {
                        return None;
                    }
                    crate::text_menu::editor_key_binding(k, has_selection)
                }),
        )
    }
}

pub fn reaction_label<'a>(value: &str, size: u32) -> iced::widget::Text<'a> {
    text(value.to_owned())
        .size(size)
        .shaping(iced::widget::text::Shaping::Advanced)
        .font(emoji_font(value))
}

pub fn emoji_view<'a>(value: &str, size: u32) -> iced::Element<'a, Message> {
    if let Some(handle) = crate::platform::emoji::render(value, size) {
        iced::widget::image(handle)
            .width(size as f32)
            .height(size as f32)
            .into()
    } else {
        reaction_label(value, size).into()
    }
}

pub fn emoji_font(value: &str) -> iced::Font {
    iced::Font::with_name(if crate::platform::emoji::is_flag(value) {
        "Twemoji Mozilla"
    } else {
        "Segoe UI Emoji"
    })
}

pub(crate) fn panel_x(anchor: iced::Rectangle, width: f32, view: iced::Rectangle) -> f32 {
    let right = view.x + view.width - width - 8.;
    let x = if anchor.width > 0. && anchor.x + anchor.width + 6. > right {
        anchor.x - width - 6.
    } else {
        anchor.x + anchor.width + 4.
    };
    x.min(right).max(view.x + 8.)
}

pub(crate) fn dialog_button(label: &str) -> iced::widget::Button<'_, Message> {
    button(iced::widget::container(settings::heading(label).size(13)).center_y(ACTION_HEIGHT))
        .padding([0, 13])
        .style(crate::style::secondary)
}

pub(crate) fn save_actions<'a>() -> iced::widget::Row<'a, Message> {
    row![
        space().width(Length::Fill),
        dialog_button("Cancel").on_press(Message::Cancel),
        dialog_button("Save")
            .style(crate::style::primary)
            .on_press(Message::Save)
    ]
    .spacing(8)
}

pub(super) fn command<'a>(
    label: &'a str,
    hint: &'a str,
    msg: Message,
) -> iced::widget::Button<'a, Message> {
    let danger = matches!(msg, Message::Delete);
    let hint = if danger { "" } else { hint };
    button(
        row![
            text(label).size(13),
            space().width(Length::Fill),
            text(hint).size(12).style(|theme| text::Style {
                color: Some(crate::style::palette(theme).quiet),
            })
        ]
        .align_y(Alignment::Center),
    )
    .style(move |theme, status| {
        let mut style = crate::view::action_style(theme, status);
        if danger {
            style.text_color = crate::style::palette(theme).danger;
        }
        style
    })
    .padding([9, 9])
    .height(35)
    .on_press(msg)
}

pub(super) fn menu_item(label: &str, message: Message) -> iced::widget::Button<'_, Message> {
    button(text(label).size(13))
        .width(Length::Fill)
        .height(35)
        .padding(9)
        .style(crate::view::action_style)
        .on_press(message)
}

pub(crate) fn duration(m: i64) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m} min"),
    }
}

#[test]
fn duration_units() {
    assert_eq!(duration(180), "3h");
    assert_eq!(duration(195), "3h 15 min");
    assert_eq!(duration(15), "15 min");
}

#[test]
fn description_pixels_stay_inside_the_editor() {
    use iced::{widget::container, Color, Font, Pixels, Size, Theme};
    use iced_core::renderer::Headless;
    let mut editor = Editor::new(Panel::MenuDescription, (0, 60));
    let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
    for (panel, height) in [(Panel::MenuDescription, 50.), (Panel::Details, 90.)] {
        editor.panel = panel;
        let numbers =
            "1234567890".repeat(5) + "Review notes, then work through the practice problems.";
        for sample in [
            "https://music.youtube.com/watch?v=mztgYBzG4Ms&list=RDAMVMo7fgFaXKVa0",
            numbers.as_str(),
        ] {
            editor.description = text_editor::Content::with_text(&sample.repeat(4));
            let root = container(editor.description_input("Description"))
                .width(228)
                .height(height);
            let mut ui = iced_runtime::UserInterface::build(
                root,
                Size::new(300., 140.),
                Default::default(),
                &mut renderer,
            );
            ui.draw(
                &mut renderer,
                &Theme::Dark,
                &Default::default(),
                iced::mouse::Cursor::Unavailable,
            );
            for scale in [1., 1.25, 1.5, 1.75, 2.] {
                let size = Size::new((300. * scale) as u32, (140. * scale) as u32);
                let pixels = renderer.screenshot(size, scale, Color::BLACK);
                assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 128));
                for (i, p) in pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p[0] > 128)
                {
                    let (x, y) = (i % size.width as usize, i / size.width as usize);
                    assert!(
                        x as f32 <= 228. * scale && y as f32 <= height * scale,
                        "{panel:?} {scale} at {x},{y} {p:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn menu_description_grows_with_the_draft_and_stops_at_five_lines() {
    use iced_core::{layout::Limits, widget::Tree};
    let renderer = iced::Renderer::new(iced::Font::with_name("Segoe UI"), iced::Pixels(14.));
    let mut editor = Editor::new(Panel::MenuDescription, (0, 60));
    for lines in [1, 3, 5, 8, 2] {
        editor.description = text_editor::Content::with_text(&vec!["Line"; lines].join("\n"));
        let mut input = editor.description_input("Description");
        let mut tree = Tree::new(&input);
        let bounds = input.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &Limits::new(iced::Size::ZERO, iced::Size::new(252., f32::INFINITY)),
        );
        assert_eq!(
            bounds.size().height,
            12. + lines.min(5) as f32 * MENU_LINE_HEIGHT,
            "{lines} lines"
        );
    }
}
