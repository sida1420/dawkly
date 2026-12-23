use super::datetime::{clock_button, date_button, Target};
use super::settings::pick;
use super::*;
use crate::{now, session::id};
use chrono::{DateTime, NaiveDate};
use dawkly_core::{
    calendar::{clock_minutes, DAY, WEEK},
    workspace::recurrence::{RepeatPlan, SuggestionKind},
};
use iced::widget::column;

fn break_button(series: &str, compact: bool) -> Element<'static, Message> {
    let apply = Message::BreakRepeat(series.to_owned());
    let button = if compact {
        settings::small_button("Break", apply)
    } else {
        action("Break repeat", apply)
    };
    iced::widget::mouse_area(button)
        .on_enter(Message::PreviewBreak(Some(series.to_owned())))
        .on_exit(Message::PreviewBreak(None))
        .into()
}

pub fn date(day: i64) -> String {
    DateTime::from_timestamp(day * 86400, 0)
        .unwrap()
        .format("%Y-%m-%d")
        .to_string()
}
fn week_label(start: i64) -> String {
    let first = DateTime::from_timestamp(start * 60, 0).unwrap();
    let last = first + chrono::Duration::days(6);
    use chrono::Datelike;
    let format = if first.year() != last.year() {
        "%b %-d, %Y"
    } else {
        "%b %-d"
    };
    let end = if first.month() == last.month() {
        "%-d, %Y"
    } else {
        "%b %-d, %Y"
    };
    format!("{} – {}", first.format(format), last.format(end))
}
pub fn day(s: &str) -> Option<i64> {
    Some(
        NaiveDate::parse_from_str(s, "%Y-%m-%d")
            .ok()?
            .and_hms_opt(0, 0, 0)?
            .and_utc()
            .timestamp()
            / 86400,
    )
}
fn focus_label(theme: &iced::Theme, focused: bool) -> iced::widget::text::Style {
    iced::widget::text::Style {
        color: focused.then(|| crate::style::palette(theme).accent),
    }
}
pub(crate) fn weekdays(first: i64) -> impl Iterator<Item = usize> {
    (0..7).map(move |offset| (first as usize + offset) % 7)
}
impl Editor {
    pub fn set_repeat(
        &mut self,
        b: &Block,
        settings: RepeatSettings,
        grid: &crate::timetable::Grid,
    ) {
        self.every = settings.interval.to_string();
        self.until = settings.until_day.map(date).unwrap_or_default();
        self.start = grid.time(settings.minute);
        let end_minute = (settings.minute + settings.duration).rem_euclid(DAY);
        let wrap = i64::from(end_minute <= settings.minute);
        let base = end_minute - settings.minute + wrap * DAY;
        let extra_days = (settings.duration - base).max(0) / DAY;
        self.end = grid.time(end_minute);
        self.repeat_days = extra_days.to_string();
        self.repeat = Some(settings);
        self.repeat_source = Some(b.clone());
    }
    fn settings_for_repeat(&self) -> Option<RepeatSettings> {
        let mut r = self.repeat.clone()?;
        r.interval = self.every.parse().ok()?;
        if !self.until.is_empty() {
            r.until_day = Some(day(&self.until)?);
        } else {
            r.until_day = None;
        }
        let start = clock_minutes(&self.start).filter(|&m| m < DAY)?;
        let end = clock_minutes(&self.end)?;
        let extra_days: i64 = if self.repeat_days.trim().is_empty() {
            0
        } else {
            self.repeat_days.trim().parse().ok()?
        };
        if extra_days < 0 {
            return None;
        }
        let wrap = i64::from(end <= start);
        let duration = extra_days
            .checked_mul(DAY)?
            .checked_add((end - start) + wrap * DAY)?;
        if duration <= 0 {
            return None;
        }
        r.minute = start;
        r.duration = duration;
        Some(r)
    }
}
impl App {
    pub fn planning_target(&self) -> bool {
        self.runtime
            .prompt
            .as_ref()
            .is_some_and(|p| p.target * DAY == self.grid.week)
    }
    pub fn copy_preview_active(&self) -> bool {
        self.shift && (self.copy_hover || self.copy_focus)
    }
    pub fn previous_week_blocks(&self) -> Vec<dawkly_core::workspace::Block> {
        self.session
            .data
            .schedule
            .copy_week(self.grid.week.div_euclid(DAY), |_| true, id)
            .blocks
    }
    pub fn preview_previous(&mut self) {
        if self.editor.is_some() || !self.planning {
            return;
        }
        let blocks = if self.copy_preview_active() {
            self.previous_week_blocks()
        } else {
            Vec::new()
        };
        self.grid.preview(blocks, false);
    }
    pub fn preview_week(&mut self, week: i64) {
        self.grid.week = week;
        self.grid.refresh(&self.session.data.schedule);
        if let Some(plan) = &self.import {
            self.grid.include_activities(&plan.schedule);
        }
    }
    pub fn refresh_copy(&mut self) {
        let Some(e) = self.editor.as_mut() else {
            return;
        };
        let origin = self.grid.week - WEEK;
        let copy = self.session.data.schedule.copy_week(
            self.grid.week.div_euclid(DAY),
            |b| {
                let day = (b.start - origin).div_euclid(DAY);
                e.days[day as usize] && !e.excluded.iter().any(|key| key == b.group_id())
            },
            id,
        );
        self.grid.preview(copy.blocks, false);
        e.skipped = copy.skipped;
    }
    pub fn repeat_plan(&self, e: &Editor) -> Option<RepeatPlan> {
        self.session.data.schedule.plan_repeat(
            e.repeat_source.as_ref()?,
            e.settings_for_repeat()?,
            self.session.first_day(),
            now(),
            e.analysis.is_some(),
        )
    }
    pub fn refresh_repeat(&mut self) {
        let Some(e) = &self.editor else { return };
        let ghosts = self
            .repeat_plan(e)
            .map(|plan| {
                self.session.data.schedule.repeat_preview(
                    plan,
                    &self.grid.blocks,
                    self.grid.week,
                    id,
                )
            })
            .unwrap_or_default();
        self.grid.preview(ghosts, true);
    }
    pub fn suggest(&mut self, id: String) -> iced::Task<Message> {
        let s = &self.session.data.schedule;
        let Some(suggestion) = s
            .analyze_week(now(), self.session.first_day(), self.grid.week)
            .into_iter()
            .find(|s| matches!(s.kind, SuggestionKind::Repeat) && s.evidence[1].id == id)
        else {
            return iced::Task::none();
        };
        let b = suggestion.evidence[1];
        let mut e = Editor::new(Panel::Repeat, (b.start, b.end));
        e.name = self.grid.name(b).to_owned();
        e.set_repeat(b, suggestion.settings(s), &self.grid);
        e.analysis = self.editor.take().map(Box::new);
        self.editor = Some(e);
        self.refresh_repeat();
        iced::Task::none()
    }
    fn copy_choices(&self) -> Vec<Block> {
        let from = self.grid.week - WEEK;
        let mut seen = std::collections::HashSet::new();
        self.session
            .data
            .schedule
            .in_range(from, self.grid.week)
            .into_iter()
            .filter(|a| {
                a.start >= from
                    && (a.profile.series_id.is_none() || a.profile.original_start != Some(a.start))
                    && seen.insert(a.group_id().to_string())
            })
            .collect()
    }
    pub fn copy_controls(&self, e: &Editor) -> Vec<(String, Message)> {
        let check = |on| if on { "checked" } else { "unchecked" };
        let mut items: Vec<_> = weekdays(self.session.first_day())
            .enumerate()
            .map(|(i, d)| {
                let day = [
                    "Sunday",
                    "Monday",
                    "Tuesday",
                    "Wednesday",
                    "Thursday",
                    "Friday",
                    "Saturday",
                ][d];
                (
                    format!("{day} {}", check(e.days[i])),
                    Message::Field(Field::CopyDay(i)),
                )
            })
            .collect();
        for b in self.copy_choices() {
            let id = b.group_id().to_string();
            items.push((
                format!(
                    "{} {}",
                    self.grid.name(&b),
                    check(!e.excluded.contains(&id))
                ),
                Message::Field(Field::CopyActivity(id)),
            ));
        }
        items.push(("Cancel".into(), Message::Cancel));
        if !self.grid.ghosts.is_empty() {
            items.push(("Copy blocks".into(), Message::Save));
        }
        items
    }
    pub fn planning_panel<'a>(
        &'a self,
        e: &'a Editor,
        footer: &mut Option<iced::widget::Row<'a, Message>>,
    ) -> (&'static str, iced::widget::Column<'a, Message>) {
        let mut c = column![].spacing(8);
        let schedule = &self.session.data.schedule;
        let title = match e.panel {
            Panel::Repeat => {
                let r = e.repeat.as_ref().unwrap();
                c = c.push(text(&e.name)).push(
                    row![
                        text("Every").size(14),
                        crate::text_menu::input(
                            text_input("1", &e.every)
                                .width(60)
                                .on_input(|s| Message::Field(Field::Interval(s)))
                        ),
                        pick(
                            "Days",
                            r.unit == Unit::Days,
                            Message::Field(Field::Unit(Unit::Days))
                        ),
                        pick(
                            "Weeks",
                            r.unit == Unit::Weeks,
                            Message::Field(Field::Unit(Unit::Weeks))
                        )
                    ]
                    .spacing(5)
                    .align_y(Alignment::Center),
                );
                if r.unit == Unit::Weeks {
                    let mut days = row![].spacing(1);
                    for d in weekdays(self.session.first_day()) {
                        let label = ["Su", "Mo", "Tu", "We", "Th", "Fr", "Sa"][d];
                        days = days.push(pick(
                            label,
                            r.weekdays.contains(&(d as i64)),
                            Message::Field(Field::Day(d as i64)),
                        ));
                    }
                    c = c.push(days);
                }
                c = c
                    .push(time_fields(e))
                    .push(
                        row![
                            text("Extra days").size(13),
                            crate::text_menu::input(
                                text_input("0", &e.repeat_days)
                                    .width(56)
                                    .on_input(|s| Message::Field(Field::RepeatDays(s)))
                                    .on_submit(Message::Save)
                            )
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    )
                    .push(
                        row![
                            pick(
                                "No end",
                                e.until.is_empty(),
                                Message::Field(Field::Until(String::new()))
                            ),
                            date_button(&e.until, Target::Until, e.range.0.div_euclid(DAY) + 28)
                        ]
                        .spacing(6),
                    );
                if self.repeat_plan(e).is_some() {
                    *footer = Some(save_actions());
                } else {
                    c = c.push(text("Choose a valid time and a future occurrence.").size(13));
                }
                if let Some(series) = e
                    .repeat_source
                    .as_ref()
                    .and_then(|b| b.profile.series_id.as_ref())
                {
                    c = c.push(break_button(series, false));
                }
                "Repeat"
            }
            Panel::Suggestions => {
                let at = now();
                let suggestions =
                    schedule.analyze_week(at, self.session.first_day(), self.grid.week);
                if suggestions.is_empty() {
                    c = c.push(text("No repeat suggestions right now.").size(13));
                }
                for suggestion in suggestions {
                    let b = suggestion.evidence[1];
                    let (button, settings) = match suggestion.kind {
                        SuggestionKind::Repeat => (
                            settings::small_button("Create", Message::Suggest(b.id.clone())).into(),
                            suggestion.settings(schedule),
                        ),
                        SuggestionKind::Break => {
                            let Some(id) = b.profile.series_id.clone() else {
                                continue;
                            };
                            (break_button(&id, true), schedule.repeat_settings(b))
                        }
                    };
                    let details = format!(
                        "{} at {} for {}",
                        self.grid.name(b),
                        self.grid.time(settings.minute),
                        duration(settings.duration).replace(' ', "\u{a0}")
                    );
                    let cadence = match (settings.unit, settings.interval) {
                        (Unit::Days, 1) => "Daily".to_owned(),
                        (Unit::Days, n) => format!("Every {n} days"),
                        (Unit::Weeks, n) => {
                            let frequency = if n == 1 {
                                "Weekly".to_owned()
                            } else {
                                format!("Every {n} weeks")
                            };
                            let days = settings
                                .weekdays
                                .iter()
                                .map(|&d| {
                                    ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][d as usize]
                                })
                                .collect::<Vec<_>>()
                                .join(", ");
                            format!("{frequency} ({days})")
                        }
                    };

                    c = c.push(
                        row![
                            text(format!("{cadence} · {details}"))
                                .size(14)
                                .width(Length::Fill)
                                .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                            button
                        ]
                        .spacing(8)
                        .align_y(Alignment::Center),
                    );
                }
                "Analyze"
            }
            Panel::CopyWeek => {
                let mut days = row![].spacing(4);
                let from = self.grid.week - WEEK;
                for (label, start) in [("From", from), ("To", self.grid.week)] {
                    c = c.push(row![
                        text(label).size(13).width(44),
                        text(week_label(start)).size(13)
                    ]);
                }
                for (i, weekday) in weekdays(self.session.first_day()).enumerate() {
                    let selected = e.days[i];
                    let focused = e.menu_focus == Some(i);
                    days = days.push(
                        column![
                            checkbox(selected)
                                .on_toggle(move |_| Message::Field(Field::CopyDay(i))),
                            text(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"][weekday])
                                .size(12)
                                .style(move |theme| focus_label(theme, focused))
                        ]
                        .spacing(3)
                        .align_x(Alignment::Center)
                        .width(Length::FillPortion(1)),
                    );
                }
                c = c.push(days);
                let mut choices = Vec::new();
                for (i, a) in self.copy_choices().iter().enumerate() {
                    let focused = e.menu_focus == Some(i + 7);
                    let id = a.group_id().to_string();
                    choices.push(
                        row![
                            checkbox(!e.excluded.contains(&id)).on_toggle(move |_| {
                                Message::Field(Field::CopyActivity(id.clone()))
                            }),
                            super::color::activity_swatch(a.color.parse().unwrap_or(Color::WHITE)),
                            text(self.grid.name(a).to_owned())
                                .size(13)
                                .style(move |theme| focus_label(theme, focused))
                        ]
                        .align_y(Alignment::Center)
                        .spacing(5)
                        .width(Length::FillPortion(1)),
                    );
                }
                let cancel = 7 + choices.len();
                if choices.is_empty() {
                    c = c.push(text("There are no blocks to copy.").size(13));
                } else {
                    let mut items = choices.into_iter();
                    while let Some(left) = items.next() {
                        let mut pair = row![left].spacing(8);
                        if let Some(right) = items.next() {
                            pair = pair.push(right);
                        }
                        c = c.push(pair);
                    }
                    c = c.push(
                        text(format!(
                            "{} to add · {} exact duplicates skipped",
                            self.grid.ghosts.len(),
                            e.skipped
                        ))
                        .size(13),
                    );
                }
                *footer = Some(
                    row![
                        space().width(Length::Fill),
                        dialog_button("Cancel")
                            .style(if e.menu_focus == Some(cancel) {
                                crate::style::selected
                            } else {
                                crate::view::action_style
                            })
                            .on_press(Message::Cancel),
                        dialog_button("Copy blocks")
                            .style(if e.menu_focus == Some(cancel + 1) {
                                crate::style::selected
                            } else {
                                crate::style::primary
                            })
                            .on_press_maybe(
                                (!self.grid.ghosts.is_empty()).then_some(Message::Save),
                            )
                    ]
                    .spacing(6),
                );
                "Copy previous week"
            }
            Panel::Export => {
                c = c
                    .push(text("From").size(13))
                    .push(date_button(&e.start, Target::From, self.grid.week / DAY))
                    .push(text("Through").size(13))
                    .push(date_button(
                        &e.end,
                        Target::Through,
                        self.grid.week / DAY + 6,
                    ))
                    .push(
                        checkbox(e.remember)
                            .label("Include notes")
                            .on_toggle(Message::Remember),
                    )
                    .push(
                        dialog_button("Export")
                            .style(crate::style::primary)
                            .on_press(Message::Save),
                    );
                "Export range"
            }
            Panel::Import => {
                if let Some(plan) = &self.import {
                    c = c.push(text(format!(
                        "{} to add · {} skipped",
                        plan.added, plan.skipped
                    )));
                    let mut weeks: Vec<_> = self
                        .grid
                        .ghosts
                        .iter()
                        .map(|b| crate::session::week_start(b.start, self.session.first_day()))
                        .collect();
                    weeks.sort_unstable();
                    weeks.dedup();
                    if weeks.len() > 1 {
                        for week in weeks {
                            c = c.push(pick(
                                date(week / DAY),
                                week == self.grid.week,
                                Message::PreviewWeek(week),
                            ));
                        }
                    }
                    *footer = Some(row![dialog_button("Import blocks")
                        .style(crate::style::primary)
                        .on_press_maybe((plan.added != 0).then_some(Message::Save)),]);
                }
                "Import range"
            }
            _ => unreachable!(),
        };
        (title, c)
    }
}
pub fn time_fields(e: &Editor) -> iced::widget::Row<'_, Message> {
    row![
        column![
            settings::heading("Start").size(13),
            row![
                crate::text_menu::input(
                    text_input("HH:MM", &e.start)
                        .padding([8, 8])
                        .id("start")
                        .on_input(Message::Start)
                        .on_submit(Message::Save)
                ),
                clock_button(&e.start, Target::Start)
            ]
            .spacing(4)
            .align_y(Alignment::Center)
        ]
        .spacing(4),
        column![
            settings::heading("End").size(13),
            row![
                crate::text_menu::input(
                    text_input("HH:MM", &e.end)
                        .padding([8, 8])
                        .on_input(Message::End)
                        .on_submit(Message::Save)
                ),
                clock_button(&e.end, Target::End)
            ]
            .spacing(4)
            .align_y(Alignment::Center)
        ]
        .spacing(4)
    ]
    .spacing(12)
}

#[test]
fn weekday_order_preserves_calendar_ids() {
    assert_eq!(weekdays(0).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(weekdays(1).collect::<Vec<_>>(), [1, 2, 3, 4, 5, 6, 0]);
}
