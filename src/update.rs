mod editors;
mod lifecycle;
mod persistence;
mod runtime;
mod timetable;

use super::{
    platform::{self, tray},
    App, CloseIntent, Message,
};
use iced::{keyboard, window, Subscription, Task};

impl App {
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(tray::events),
            Subscription::run(platform::system_theme_events),
            window::close_requests().map(Message::Close),
            iced::event::listen_with(|ev, status, id| match ev {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) if status == iced::event::Status::Captured => Some(Message::CapturedEscape),
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    Some(Message::Key(key, modifiers))
                }
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                    Some(Message::Shift(m.shift()))
                }
                iced::Event::Window(window::Event::Rescaled(scale)) => {
                    Some(Message::DisplayScale(id, scale))
                }
                iced::Event::Window(window::Event::Focused) => Some(Message::Focused(id)),
                iced::Event::Window(window::Event::Unfocused) => Some(Message::Blur(id)),
                _ => None,
            }),
        ];
        if self.main.is_some() || self.popup.is_some() {
            subs.push(iced::time::every(std::time::Duration::from_secs(30)).map(|_| Message::Tick));
        }
        if self.main.is_some() && self.grid.cue.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(16)).map(Message::CueFrame),
            );
        }
        if self.overflow.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(80))
                    .map(|_| Message::CheckOverflow),
            );
        }
        Subscription::batch(subs)
    }

    pub fn update(&mut self, msg: Message) -> Task<Message> {
        let task = self.update_inner(msg);
        self.sync_insets();
        task
    }

    fn should_ignore_while_pending(msg: &Message) -> bool {
        !matches!(
            msg,
            Message::Quit
                | Message::Close(_)
                | Message::Saved(..)
                | Message::FileDone(..)
                | Message::SoundMutated(..)
                | Message::Runtime(_)
                | Message::SystemTheme(_)
                | Message::RecreateTray
                | Message::CueFrame(_)
                | Message::Tick
                | Message::Open
                | Message::DisplayScale(..)
                | Message::Shift(_)
                | Message::CopyHover(_)
                | Message::Blur(_)
        )
    }

    fn prepare_message(&mut self, mut msg: Message) -> Result<Message, Task<Message>> {
        if self.gesture.is_some()
            && matches!(
                msg,
                Message::Key(..) | Message::PlanWeek | Message::QuickCopy | Message::CopyHover(_)
            )
        {
            return Err(Task::none());
        }
        if self.session.pending && Self::should_ignore_while_pending(&msg) {
            return Err(Task::none());
        }
        if matches!(
            msg,
            Message::At(..)
                | Message::Link(_)
                | Message::Slot(..)
                | Message::Group(_)
                | Message::EndRuler(_)
                | Message::Drop(_)
        ) {
            self.finish_gesture();
        }
        // A command clicked during inline editing runs against the committed block.
        if matches!(
            msg,
            Message::Panel(_)
                | Message::Link(_)
                | Message::React(_)
                | Message::Duplicate
                | Message::Delete
        ) {
            match self.flush_description_before(msg) {
                crate::actions::DeferredCommand::Save(task) => return Err(task),
                crate::actions::DeferredCommand::Proceed(original) => msg = original,
            }
        }
        if matches!(
            msg,
            Message::Group(_)
                | Message::Slot(..)
                | Message::Context(_)
                | Message::Select(..)
                | Message::CornerEdit(..)
                | Message::Drop(_)
        ) {
            if self.copy_focus {
                self.copy_focus = false;
                self.preview_previous();
            }
            self.grid.focus = None;
        }
        Ok(msg)
    }

    fn handle_key_message(
        &mut self,
        key: keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let window = self
            .main
            .filter(|_| self.handle != 0 && self.popup.is_none());
        let previous = window.map(|id| (id, self.title(id)));
        let task = self.key(key, modifiers);
        if let Some((id, old)) = previous {
            let new = self.title(id);
            if new != old {
                // SAFETY: this handler runs synchronously on the live main window.
                unsafe {
                    dawkly_frame::announce(self.handle as _, &new);
                }
            }
        }
        task
    }

    fn update_inner(&mut self, msg: Message) -> Task<Message> {
        if matches!(&msg, Message::Key(keyboard::Key::Character(c),m) if m.control() && m.shift() && c.eq_ignore_ascii_case("q"))
        {
            return self.request_close(CloseIntent::Quit);
        }
        let msg = match self.prepare_message(msg) {
            Ok(msg) => msg,
            Err(task) => return task,
        };
        match msg {
            Message::Init
            | Message::SystemTheme(_)
            | Message::RecreateTray
            | Message::Handle(..)
            | Message::DisplayScale(..)
            | Message::Open
            | Message::Popup(_)
            | Message::Focused(_)
            | Message::CheckOverflow
            | Message::Quit
            | Message::Close(_)
            | Message::Blur(_) => self.handle_lifecycle(msg),

            Message::Saved(..)
            | Message::File(_)
            | Message::FileDone(_)
            | Message::Folder
            | Message::Link(_)
            | Message::TrayLink(_)
            | Message::PreviewSound(_)
            | Message::SoundRenameStart(_)
            | Message::SoundRenameInput(_)
            | Message::SoundRenameCommit
            | Message::SoundDelete(_)
            | Message::SoundMutated(..) => self.handle_persistence(msg),

            Message::BeginGesture
            | Message::AbortGesture
            | Message::EndRuler(_)
            | Message::Segment(..)
            | Message::Drag(_)
            | Message::DragWeek(_)
            | Message::Drop(_)
            | Message::Group(_)
            | Message::At(..)
            | Message::View(_)
            | Message::Week(_)
            | Message::Hover(..)
            | Message::LinkHover(_)
            | Message::CornerEdit(..)
            | Message::Slot(..)
            | Message::LocateNow
            | Message::CueFrame(_)
            | Message::Shift(_)
            | Message::CopyHover(_)
            | Message::QuickCopy
            | Message::Planning
            | Message::PreviewWeek(_) => self.handle_timetable(msg),

            Message::Runtime(_)
            | Message::PlanWeek
            | Message::FinishPlan(_)
            | Message::Tick
            | Message::MuteMenu(_)
            | Message::MuteHover(_)
            | Message::ShowMute(_)
            | Message::Mute(_)
            | Message::MuteTomorrow
            | Message::Startup(_) => self.handle_runtime(msg),

            // Canvas already rolled a captured drag back. A text field instead
            // consumes Escape to unfocus itself, so also dismiss its own layer.
            Message::CapturedEscape => {
                if self.editor.is_some() || self.popup.is_some() {
                    return self.update(Message::Key(
                        keyboard::Key::Named(keyboard::key::Named::Escape),
                        keyboard::Modifiers::empty(),
                    ));
                }
                Task::none()
            }
            Message::Key(key, modifiers) => self.handle_key_message(key, modifiers),
            Message::Ignore => Task::none(),

            other => self.handle_editor(other),
        }
    }
}
