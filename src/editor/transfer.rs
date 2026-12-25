//! A date transfer previews the same move/copy plan as a pointer drag.
use super::{
    planning::{date, day},
    settings::pick,
    *,
};
use dawkly_core::calendar::{clock_minutes, Transfer, DAY};
use iced::widget::{column, text_input};

pub struct Draft {
    sources: Vec<Block>,
    pub(crate) date: String,
    pub(crate) time: String,
    pub mode: Transfer,
}
#[derive(Clone)]
pub enum Input {
    Date(String),
    Time(String),
    Offset(i64),
    Mode(Transfer),
}

impl Draft {
    pub fn new(sources: Vec<Block>) -> Self {
        let start = sources[0].start;
        Self {
            sources,
            date: date(start.div_euclid(DAY)),
            time: clock(start),
            mode: Transfer::Move,
        }
    }
    pub fn source_ids(&self) -> impl Iterator<Item = &str> {
        self.sources.iter().map(|b| b.id.as_str())
    }
    fn plan(&self) -> Option<Vec<Block>> {
        let minute = clock_minutes(&self.time).filter(|m| *m < DAY)?;
        let target = day(&self.date)? * DAY + minute;
        let sources: Vec<_> = self.sources.iter().collect();
        self.mode.plan(&sources, target, &[])
    }
    pub fn controls(&self, valid: bool) -> iced::widget::Column<'_, Message> {
        let option =
            |label, mode| pick(label, self.mode == mode, Message::Target(Input::Mode(mode)));
        column![
            row![
                option("Move", Transfer::Move),
                option("Copy", Transfer::Copy)
            ]
            .spacing(5),
            row![
                crate::view::hint(
                    button("‹")
                        .style(crate::view::action_style)
                        .on_press(Message::Target(Input::Offset(-1))),
                    "Previous day"
                ),
                datetime::date_button(
                    &self.date,
                    datetime::Target::Destination,
                    self.sources[0].start.div_euclid(DAY)
                ),
                crate::view::hint(
                    button("›")
                        .style(crate::view::action_style)
                        .on_press(Message::Target(Input::Offset(1))),
                    "Next day"
                )
            ]
            .spacing(5),
            row![
                crate::text_menu::input(
                    text_input("HH:MM", &self.time)
                        .id("target-time")
                        .on_input(|s| Message::Target(Input::Time(s)))
                        .on_submit(Message::Save)
                ),
                datetime::clock_button(&self.time, datetime::Target::Time)
            ]
            .spacing(4)
            .align_y(iced::Alignment::Center),
            row![
                space().width(Length::Fill),
                dialog_button("Cancel").on_press(Message::Cancel),
                dialog_button(if self.mode == Transfer::Move {
                    "Move"
                } else {
                    "Copy"
                })
                .style(crate::style::primary)
                .on_press_maybe(valid.then_some(Message::Save))
            ]
            .spacing(8),
        ]
        .spacing(8)
    }
}
impl App {
    pub fn change_target(&mut self, input: Input) {
        let Some(draft) = self.editor.as_mut().and_then(|e| e.transfer.as_mut()) else {
            return;
        };
        match input {
            Input::Mode(op) => draft.mode = op,
            Input::Date(value) => draft.date = value,
            Input::Time(value) => draft.time = value,
            Input::Offset(n) => {
                let base = day(&draft.date).unwrap_or(draft.sources[0].start.div_euclid(DAY));
                if let Some(target) = chrono::DateTime::from_timestamp((base + n) * 86400, 0) {
                    draft.date = target.format("%Y-%m-%d").to_string();
                }
            }
        }
        let moving = draft.mode == Transfer::Move;
        let plan = draft.plan().unwrap_or_default();
        if let Some(b) = plan.first() {
            let week = crate::session::week_start(b.start, self.session.first_day());
            if week != self.grid.week {
                self.preview_week(week);
            }
        }
        self.grid.preview(plan, moving);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn group_preview_keeps_offsets_and_only_copies_detach() {
        let schedule: dawkly_core::workspace::Schedule =
            serde_json::from_str(include_str!("../../assets/demo.json")).unwrap();
        let mut sources = schedule.blocks[..2].to_vec();
        sources[0].profile.note = Some("Personal".into());
        let mut draft = Draft::new(sources.clone());
        assert!(draft.plan().is_none());
        draft.date = date(sources[0].start.div_euclid(DAY) + 7);
        let moved = draft.plan().unwrap();
        assert_eq!(moved[0].profile.note, sources[0].profile.note);
        assert_eq!(moved[1].start, sources[1].start + 7 * DAY);
        draft.mode = Transfer::Copy;
        assert!(draft.plan().unwrap()[0].profile.note.is_none());
        draft.time = "25:10".into();
        assert!(draft.plan().is_none());
    }
}
