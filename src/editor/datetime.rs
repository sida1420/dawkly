//! Calendar and clock choosers are local editor drafts. Only a confirmed value
//! enters the underlying transfer, repeat, export or reminder form.
use super::{
    planning::{date, day},
    transfer, App, Field, Message,
};
use chrono::{Datelike, Months, NaiveDate};
use dawkly_core::calendar::{clock_minutes, DAY};
use iced::{
    keyboard::key::Named,
    widget::{button, column, row, space, text},
    Alignment, Length,
};

#[derive(Clone, Copy, PartialEq)]
pub enum Target {
    From,
    Through,
    Until,
    Destination,
    Start,
    End,
    Time,
    Planning,
}
#[derive(Clone, Copy)]
pub enum Picker {
    Calendar(Target, NaiveDate),
    Clock(Target, i64),
}
#[derive(Clone, Copy)]
pub enum Input {
    Show(Picker),
    Select(Picker),
    Choose(Picker),
    Confirm,
    Cancel,
}

const CLOCK_ROW: f32 = 26.;
fn to_day(d: NaiveDate) -> i64 {
    d.and_hms_opt(0, 0, 0)
        .unwrap_or_else(|| unreachable!("00:00:00 is always valid"))
        .and_utc()
        .timestamp()
        / 86400
}
fn show(p: Picker) -> Message {
    Message::Picker(Input::Show(p))
}
fn selected_date(value: &str, fallback: i64) -> NaiveDate {
    let ts = day(value).unwrap_or(fallback) * 86400;
    chrono::DateTime::from_timestamp(ts, 0)
        .unwrap_or_else(|| panic!("date timestamp out of range: {ts}"))
        .date_naive()
}
pub fn calendar(value: &str, target: Target, fallback: i64) -> Message {
    show(Picker::Calendar(target, selected_date(value, fallback)))
}
pub fn date_button<'a>(
    value: &str,
    target: Target,
    fallback: i64,
) -> iced::widget::Button<'a, Message> {
    let d = selected_date(value, fallback);
    let label = if value.is_empty() {
        "Choose date".to_owned()
    } else {
        d.format("%b %-d, %Y").to_string()
    };
    button(text(format!("{label}  ▾")).size(14))
        .style(crate::style::secondary)
        .on_press(show(Picker::Calendar(target, d)))
}
pub fn clock_button<'a>(value: &str, target: Target) -> iced::Element<'a, Message> {
    crate::view::hint(
        button(iced::widget::container(crate::view::symbol('\u{E823}')).center(30))
            .style(crate::style::secondary)
            .padding(0)
            .on_press(show(Picker::Clock(
                target,
                clock_minutes(value).unwrap_or(0).rem_euclid(DAY),
            ))),
        "Choose time",
    )
}
impl Picker {
    fn step(self, offset: i64) -> Self {
        match self {
            Self::Calendar(t, d) => Self::Calendar(
                t,
                d.checked_add_signed(chrono::Duration::days(offset))
                    .unwrap_or(d),
            ),
            Self::Clock(t, m) => Self::Clock(t, (m + offset).rem_euclid(DAY)),
        }
    }
    pub fn key(self, key: Named) -> Option<Message> {
        use Named::*;
        Some(match key {
            Escape => Message::Picker(Input::Cancel),
            Enter | Space => Message::Picker(Input::Confirm),
            ArrowLeft => show(self.step(-1)),
            ArrowRight => show(self.step(1)),
            ArrowUp | ArrowDown => {
                let step = if matches!(self, Self::Calendar(..)) {
                    7
                } else {
                    60
                };
                show(self.step(if key == ArrowUp { -step } else { step }))
            }
            _ => return None,
        })
    }
}
impl App {
    pub fn picker_input(&mut self, input: Input) -> iced::Task<Message> {
        let Some(e) = &mut self.editor else {
            return iced::Task::none();
        };
        if matches!(input, Input::Show(_)) && e.picker.is_none() {
            e.picker_anchor =
                crate::platform::pointer_in_window(self.handle, self.grid.display_scale);
        }
        match input {
            Input::Show(p @ Picker::Clock(_, m)) => {
                e.picker = Some(p);
                let scroll = |id: &'static str, index: i64| {
                    iced::widget::operation::scroll_to(
                        id,
                        iced::widget::operation::AbsoluteOffset {
                            x: 0.,
                            y: (index - 2).max(0) as f32 * CLOCK_ROW,
                        },
                    )
                };
                return iced::Task::batch([
                    scroll(
                        "Hour",
                        if self.grid.twelve {
                            (m / 60 + 11) % 12
                        } else {
                            m / 60
                        },
                    ),
                    scroll("Minute", m % 60),
                ]);
            }
            Input::Show(p) => e.picker = Some(p),
            Input::Select(p) => {
                e.picker = Some(p);
                return self.apply_picker(p, false);
            }
            Input::Cancel => e.picker = None,
            Input::Choose(p) => {
                e.picker = Some(p);
                return self.picker_input(Input::Confirm);
            }
            Input::Confirm => {
                let Some(p) = e.picker.take() else {
                    return iced::Task::none();
                };
                return self.apply_picker(p, true);
            }
        }
        iced::Task::none()
    }
    fn apply_picker(&mut self, p: Picker, save_planning: bool) -> iced::Task<Message> {
        let (target, value) = match p {
            Picker::Calendar(t, d) => (t, date(to_day(d))),
            Picker::Clock(t, m) => (t, self.grid.time(m)),
        };
        let msg = match target {
            Target::Until => Message::Field(Field::Until(value)),
            Target::From | Target::Start => Message::Start(value),
            Target::Through | Target::End => Message::End(value),
            Target::Destination => Message::Target(transfer::Input::Date(value)),
            Target::Time => Message::Target(transfer::Input::Time(value)),
            Target::Planning => {
                if let Some(e) = &mut self.editor {
                    e.planning_time = value;
                }
                if save_planning {
                    Message::Save
                } else {
                    return iced::Task::none();
                }
            }
        };
        self.update(msg)
    }
    pub fn date_time_panel<'a>(&self, picker: Picker) -> iced::widget::Column<'a, Message> {
        let c = match picker {
            Picker::Calendar(t, d) => self.calendar_panel(t, d),
            Picker::Clock(t, m) => return self.clock_panel(t, m),
        };
        c.push(row![
            super::dialog_button("Back").on_press(Message::Picker(Input::Cancel)),
            space().width(Length::Fill),
            super::dialog_button("Done")
                .style(crate::style::primary)
                .on_press(Message::Picker(Input::Confirm))
        ])
    }

    fn calendar_panel<'a>(&self, t: Target, d: NaiveDate) -> iced::widget::Column<'a, Message> {
        let mut c = column![].spacing(5);
        let month = d.with_day(1).unwrap_or(d);
        let shift = |v: Option<NaiveDate>| show(Picker::Calendar(t, v.unwrap_or(d)));
        c = c.push(
            row![
                crate::view::hint(
                    button("‹")
                        .style(crate::view::action_style)
                        .on_press(shift(month.checked_sub_months(Months::new(1)))),
                    "Previous month"
                ),
                text(d.format("%B %Y").to_string())
                    .size(15)
                    .center()
                    .width(Length::Fill),
                crate::view::hint(
                    button("›")
                        .style(crate::view::action_style)
                        .on_press(shift(month.checked_add_months(Months::new(1)))),
                    "Next month"
                )
            ]
            .align_y(Alignment::Center),
        );
        let start = crate::session::week_start(to_day(month) * DAY, self.session.first_day()) / DAY;
        let mut headings = row![];
        for i in 0..7 {
            headings = headings.push(
                text(
                    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]
                        [((self.session.first_day() + i) % 7) as usize],
                )
                .size(12)
                .center()
                .width(Length::FillPortion(1)),
            )
        }
        c = c.push(headings);
        for w in 0..6 {
            let mut r = row![];
            for i in 0..7 {
                let n = start + w * 7 + i;
                let day = chrono::DateTime::from_timestamp(n * 86400, 0)
                    .unwrap_or_else(|| panic!("calendar day out of range: {n}"))
                    .date_naive();
                let mut label = text(day.day().to_string())
                    .size(14)
                    .center()
                    .width(Length::Fill);
                if day.month() != month.month() {
                    label = label.color(iced::Color::from_rgb8(135, 135, 135));
                }
                let b = button(label)
                    .width(Length::FillPortion(1))
                    .padding([4, 0])
                    .on_press(Message::Picker(Input::Choose(Picker::Calendar(t, day))));
                r = r.push(
                    b.style(move |theme, status| crate::style::choice(theme, status, day == d)),
                );
            }
            c = c.push(r);
        }
        c
    }

    fn clock_panel<'a>(&self, t: Target, m: i64) -> iced::widget::Column<'a, Message> {
        let choice = |label: String, value: i64| {
            let p = Picker::Clock(t, value);
            let b = button(text(label).size(13).center().width(48))
                .height(CLOCK_ROW)
                .padding([4, 0])
                .on_press(Message::Picker(Input::Select(p)));
            b.style(move |theme, status| crate::style::choice(theme, status, value == m))
        };
        let twelve = self.grid.twelve;
        let mut hours = column![];
        for h in if twelve { 1..13 } else { 0..24 } {
            let hour = if twelve { h % 12 + (m / 720) * 12 } else { h };
            hours = hours.push(choice(format!("{h:02}"), hour * 60 + m % 60));
        }
        let minutes = (0..60).fold(column![], |col, i| {
            col.push(choice(format!("{i:02}"), m / 60 * 60 + i))
        });
        let heading = |s: &'static str| {
            super::settings::heading(s)
                .size(13)
                .center()
                .width(48)
                .height(22)
        };
        let list = |name: &'static str, items: iced::widget::Column<'a, Message>| {
            column![
                heading(name),
                iced::widget::container(
                    crate::style::scroll(items)
                        .id(name)
                        .height(CLOCK_ROW * 5.)
                        .width(60)
                )
                .padding(2)
                .style(crate::style::panel)
            ]
        };
        let mut parts = row![list("Hour", hours), list("Minute", minutes)].spacing(8);
        if twelve {
            parts = parts.push(column![
                heading("Period"),
                choice("AM".into(), m % 720),
                choice("PM".into(), m % 720 + 720)
            ]);
        }
        let width = if twelve { 192. } else { 136. };
        column![
            parts,
            row![
                space().width(Length::Fill),
                super::dialog_button("Done")
                    .style(crate::style::primary)
                    .on_press(Message::Picker(Input::Confirm))
            ]
        ]
        .width(width)
        .spacing(5)
    }
}
