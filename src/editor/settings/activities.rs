use crate::{App, Message};

impl App {
    pub(super) fn activities_settings(&self) -> iced::widget::Column<'_, Message> {
        self.library()
    }
}
