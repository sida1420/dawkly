use super::{options, pair, preference_row, section, small_button, switch};
use crate::{editor::Panel, files::FileAction, App, Message};
use iced::widget::{column, container, row, text};

impl App {
    pub(super) fn system_settings(&self, compact: bool) -> iced::widget::Column<'_, Message> {
        let p = &self.session.data.preferences;
        let startup = if crate::platform::host::installed() {
            let mut col = column![].push(preference_row(
                "Start at sign-in",
                switch(self.startup).on_toggle(Message::Startup),
            ));
            if self.startup_blocked {
                col = col.push(
                    container(
                        text("Disabled in Windows Startup Apps (Task Manager). Re-enable Dawkly there to start automatically.")
                            .size(12)
                            .color(crate::style::colors(self.dark()).danger),
                    )
                    .padding([2, 6]),
                );
            }
            Some(col.push(preference_row(
                "When Dawkly starts",
                options(
                    "startupMode",
                    p["startupMode"].as_str().unwrap_or("smart"),
                    &[
                        ("Smart daily", "smart"),
                        ("Always open", "open"),
                        ("Always tray", "tray"),
                    ],
                ),
            )))
        } else {
            None
        };
        let data = column![
            preference_row(
                "Backup and restore",
                row![
                    small_button("Export…", Message::File(FileAction::Backup)),
                    small_button("Restore…", Message::File(FileAction::Restore)),
                ]
                .spacing(6),
            ),
            preference_row(
                "Date range",
                row![
                    small_button("Export…", Message::Panel(Panel::Export)),
                    small_button("Import…", Message::File(FileAction::Import)),
                ]
                .spacing(6),
            ),
            preference_row("Data folder", small_button("Open folder", Message::Folder)),
            preference_row(
                "App preferences",
                small_button("Reset preferences", Message::Panel(Panel::Reset)),
            ),
        ];

        let data = section("Data", data);
        if let Some(startup) = startup {
            pair(compact, section("Startup", startup), data)
        } else {
            column![data]
        }
    }
}
