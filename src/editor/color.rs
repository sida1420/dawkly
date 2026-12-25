//! Keep HSV while dragging. Recomputing it from RGB loses hue on a gray swatch.
use super::{Editor, Field, Message, COLORS};
use iced::{
    widget::{button, column, row, slider, text, text_input},
    Alignment, Color, Length,
};

pub fn hex(value: &str) -> Option<String> {
    let value = value.trim();
    let digits = value.strip_prefix('#').unwrap_or(value);
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let hex = match digits.len() {
        3 => digits.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => digits.to_string(),
        _ => return None,
    };
    Some(format!("#{}", hex.to_ascii_lowercase()))
}
fn hsv(color: &str) -> [f32; 3] {
    let c = hex(color)
        .and_then(|s| s.parse::<Color>().ok())
        .unwrap_or(Color::BLACK);
    let max = c.r.max(c.g).max(c.b);
    let d = max - c.r.min(c.g).min(c.b);
    let h = if d == 0. {
        0.
    } else if c.r.to_bits() == max.to_bits() {
        (c.g - c.b) / d
    } else if c.g.to_bits() == max.to_bits() {
        2. + (c.b - c.r) / d
    } else {
        4. + (c.r - c.g) / d
    };
    [
        (60. * h).rem_euclid(360.),
        if max == 0. { 0. } else { 100. * d / max },
        max * 100.,
    ]
}
fn channel_color([h, s, v]: [f32; 3]) -> Color {
    let h = h.rem_euclid(360.) / 60.;
    let v = v / 100.;
    let d = s * v / 100.;
    let x = d * (1. - (h % 2. - 1.).abs());
    let [r, g, b] = match h as u8 {
        0 => [d, x, 0.],
        1 => [x, d, 0.],
        2 => [0., d, x],
        3 => [0., x, d],
        4 => [x, 0., d],
        _ => [d, 0., x],
    };
    let byte = |f: f32| ((v - d + f) * 255.).round() as u8;
    Color::from_rgb8(byte(r), byte(g), byte(b))
}
fn rgb(values: [f32; 3]) -> String {
    let [r, g, b, _] = channel_color(values).into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}
pub(crate) fn activity_swatch(color: Color) -> iced::Element<'static, Message> {
    chip(color, 3)
}
pub(super) fn swatch(color: Color) -> iced::Element<'static, Message> {
    chip(color, 5)
}
fn chip(color: Color, radius: u32) -> iced::Element<'static, Message> {
    iced::widget::container(iced::widget::space())
        .width(10)
        .height(10)
        .style(move |_| iced::widget::container::Style {
            background: Some(color.into()),
            border: iced::border::rounded(radius),
            ..Default::default()
        })
        .into()
}
pub fn palette(e: &Editor) -> iced::widget::Column<'_, Message> {
    let mut colors = row![].spacing(0);
    let selected = hex(&e.color);
    let preset = selected.as_deref().filter(|s| COLORS.contains(s));
    for value in COLORS {
        let selected = preset == Some(value) && e.hsv.is_none();
        let color = value
            .parse::<Color>()
            .unwrap_or_else(|err| panic!("invalid preset color {value}: {err:?}"));
        let tile = iced::widget::container(iced::widget::space())
            .width(20)
            .height(20)
            .style(move |theme| iced::widget::container::Style {
                background: Some(color.into()),
                border: iced::border::rounded(5)
                    .width(1)
                    .color(crate::style::palette(theme).line),
                ..Default::default()
            });
        colors = colors.push(crate::view::hint(
            button(tile)
                .padding(4)
                .on_press(Message::Field(Field::Color(value.into())))
                .style(move |theme, status| {
                    let mut style = crate::style::choice(theme, status, false);
                    if selected {
                        style.border = iced::border::rounded(9)
                            .width(2)
                            .color(theme.palette().primary);
                    }
                    style
                }),
            value,
        ));
    }
    let custom = preset.is_none() || e.hsv.is_some();
    let color = selected
        .filter(|_| custom)
        .and_then(|s| s.parse::<Color>().ok())
        .unwrap_or(Color::TRANSPARENT);
    let toggle = button(
        row![swatch(color), text("Custom").size(12)]
            .align_y(Alignment::Center)
            .spacing(6),
    )
    .padding([5, 7])
    .on_press(Message::Field(Field::CustomColor));
    column![colors.align_y(Alignment::Center).push(if custom {
        toggle.style(crate::style::selected)
    } else {
        toggle.style(crate::style::secondary)
    })]
    .padding([8, 0])
}
pub fn custom(e: &Editor, values: [f32; 3]) -> iced::widget::Column<'_, Message> {
    let mut c = column![].spacing(6);
    {
        let color = hex(&e.color)
            .and_then(|v| v.parse::<Color>().ok())
            .unwrap_or(Color::TRANSPARENT);
        c = c.push(
            row![
                swatch(color),
                crate::text_menu::input(
                    text_input("#RRGGBB", &e.color)
                        .on_input(|v| Message::Field(Field::Hex(v)))
                        .width(125)
                )
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        );
        for (i, name) in ["Hue", "Saturation", "Brightness"].into_iter().enumerate() {
            // Slider paints two partial rails. Keep one continuous gradient
            // beneath the draggable handle so the color at a value stays fixed.
            let mut track = iced::gradient::Linear::new(iced::Radians(std::f32::consts::FRAC_PI_2));
            let steps = if i == 0 { 6 } else { 1 };
            for n in 0..=steps {
                let f = n as f32 / steps as f32;
                let mut stop = values;
                if i == 0 {
                    stop = [f * 360., 100., 100.];
                } else {
                    stop[i] = f * 100.;
                }
                track = track.add_stop(f, channel_color(stop));
            }

            let rail = iced::widget::container(iced::widget::space())
                .width(Length::Fill)
                .height(8)
                .style(move |_| iced::widget::container::Style {
                    background: Some(track.into()),
                    border: iced::border::rounded(5),
                    ..Default::default()
                });
            c = c.push(
                row![
                    text(name).size(12).width(72),
                    iced::widget::stack![
                        iced::widget::container(rail).center_y(24),
                        slider(
                            0.0..=if i == 0 { 360. } else { 100. },
                            values[i],
                            move |v| {
                                let mut next = values;
                                next[i] = v;
                                Message::Field(Field::Hsv(next, rgb(next)))
                            }
                        )
                        .style(move |theme, status| {
                            let mut style = slider::default(theme, status).with_circular_handle(6.);
                            style.rail.width = 8.;
                            style.rail.border = iced::border::rounded(5);
                            style.rail.backgrounds =
                                (Color::TRANSPARENT.into(), Color::TRANSPARENT.into());
                            style.handle.background = Color::WHITE.into();
                            style.handle.border_width = 1.;
                            style.handle.border_color = Color::from_rgb8(69, 69, 69);
                            style
                        })
                        .height(24)
                        .width(Length::Fill)
                    ],
                    text(format!("{:.0}", values[i])).size(12).width(30)
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            );
        }
    }
    c
}
impl Editor {
    pub fn set_custom(&mut self, value: String) {
        self.hsv = Some(hsv(&value));
        self.color = value;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn colors_round_trip_and_reject_bad_input() {
        assert_eq!(hex(" bF4 ").as_deref(), Some("#bbff44"));
        for bad in ["##ccc", "#ggg", "abcd", "12345", ""] {
            assert_eq!(hex(bad), None)
        }
        for c in COLORS
            .into_iter()
            .chain(["#000000", "#ffffff", "#969696", "#ff00ff"])
        {
            assert_eq!(rgb(hsv(c)), c)
        }
    }
}
