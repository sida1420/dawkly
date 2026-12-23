use super::{
    heading, hidden, highlight, pair, preference_row, section, segments, select, set, switch,
    ACTIONS,
};
use crate::{App, Message, Preference};
use iced::{
    widget::{button, checkbox, column, container, row, space, text},
    Alignment, Length,
};
use serde_json::json;

impl App {
    pub(super) fn timetable_settings(&self, compact: bool) -> iced::widget::Column<'_, Message> {
        let p = &self.session.data.preferences;
        let first = self.session.first_day();
        let calendar = column![
            preference_row(
                "Week starts",
                segments([
                    ("Monday", first == 1, set("firstDay", 1)),
                    ("Sunday", first == 0, set("firstDay", 0)),
                ]),
            ),
            preference_row(
                "Time format",
                segments([
                    ("12-hour", self.grid.twelve, set("clock", "12")),
                    ("24-hour", !self.grid.twelve, set("clock", "24")),
                ]),
            ),
            preference_row(
                "Snap interval",
                select(
                    self.grid.snap,
                    [5, 10, 15, 30, 60].map(|n| (format!("{n} minutes"), n)),
                    |n| set("snap", n),
                ),
            ),
            preference_row(
                "Active range",
                select(
                    p["activeRange"].as_f64().unwrap_or(1.),
                    dawkly_core::scale::RATIOS.map(|n| {
                        (
                            if n == 1. {
                                "Off".into()
                            } else {
                                format!("{n}×")
                            },
                            n,
                        )
                    }),
                    |v| set("activeRange", v),
                ),
            ),
            preference_row(
                "Count overlapping blocks separately",
                switch(!p["deduplicatePlannedTime"].as_bool().unwrap_or(false))
                    .on_toggle(|v| set("deduplicatePlannedTime", !v)),
            ),
        ];

        let mouse = column![preference_row(
            "Locate now with a mouse wiggle",
            switch(self.grid.wiggle).on_toggle(|v| set("wiggle", v)),
        )];
        let modified = ACTIONS.iter().any(|(k, _, _)| hidden(p, k));
        let mut menu = column![row![
            heading("Right-click menu").size(15),
            space().width(Length::Fill),
            button(text("Reset").size(13))
                .padding([2, 6])
                .style(crate::view::action_style)
                .on_press_maybe(modified.then(|| set("hiddenBlockActions", json!([])))),
        ]
        .align_y(Alignment::Center)]
        .spacing(3);
        for (key, label, _) in ACTIONS {
            menu = menu.push(highlight(
                container(
                    checkbox(!hidden(p, key))
                        .label(label)
                        .width(Length::Fill)
                        .size(16)
                        .text_size(14)
                        .on_toggle(move |_| Message::Preference(Preference::ToggleAction(key))),
                )
                .padding([6, 6]),
            ));
        }
        pair(
            compact,
            column![section("Calendar", calendar), section("Mouse", mouse)].spacing(22),
            menu,
        )
    }
}
