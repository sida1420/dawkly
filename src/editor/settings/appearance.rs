use super::{pair, preference_row, section, segments, select_width, set, switch};
use crate::{App, Message};
use iced::widget::column;

impl App {
    pub(super) fn appearance_settings(&self, compact: bool) -> iced::widget::Column<'_, Message> {
        let p = &self.session.data.preferences;
        let theme = p["theme"].as_str().unwrap_or("system");
        let colors = segments(
            [("Dark", "dark"), ("Light", "light"), ("System", "system")]
                .map(|(label, value)| (label, theme == value, set("theme", value))),
        );
        let blocks = column![
            preference_row(
                "Dim past blocks",
                switch(self.grid.dim_past).on_toggle(|v| set("dimPastBlocks", v)),
            ),
            preference_row(
                "Start and end times",
                switch(self.grid.times).on_toggle(|v| set("blockTimes", v)),
            ),
            preference_row(
                "Descriptions",
                select_width(
                    160,
                    p["descriptionDisplay"]
                        .as_str()
                        .unwrap_or("none")
                        .to_owned(),
                    [
                        ("None", "none"),
                        ("In block", "block"),
                        ("Right-click menu", "menu"),
                    ]
                    .map(|(a, b)| (a.to_owned(), b.to_owned())),
                    |v| set("descriptionDisplay", v),
                ),
            ),
            preference_row(
                "Compact links",
                switch(self.grid.compact_links).on_toggle(|v| set("compactLinks", v)),
            ),
        ];
        pair(
            compact,
            column![
                section("Theme", column![preference_row("Color scheme", colors)]),
                section(
                    "Details",
                    column![
                        preference_row(
                            "Activity icons",
                            switch(self.grid.icons).on_toggle(|v| set("blockIcons", v)),
                        ),
                        preference_row(
                            "Note bubbles",
                            switch(self.grid.notes).on_toggle(|v| set("blockNotes", v)),
                        ),
                        preference_row(
                            "Emoji reactions",
                            switch(self.grid.reactions).on_toggle(|v| set("blockReactions", v)),
                        ),
                    ],
                ),
            ]
            .spacing(20),
            section("Timetable blocks", blocks),
        )
    }
}
