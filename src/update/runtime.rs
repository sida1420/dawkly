use super::lifecycle::next_local_midnight;
use crate::{now, platform, runtime, App, Message};
use dawkly_core::calendar::DAY;
use iced::Task;
use std::time::Instant;

impl App {
    pub(super) fn handle_runtime(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::MuteHover(hover) => {
                self.mute_hover = None;
                if hover != self.mute_menu && self.popup.is_some() && !self.muted {
                    let start = Instant::now();
                    self.mute_hover = Some(start);
                    return Task::perform(
                        tokio::time::sleep(std::time::Duration::from_millis(180)),
                        move |()| Message::ShowMute(start),
                    );
                }
            }
            Message::ShowMute(start) if self.mute_hover == Some(start) => {
                return self.update(Message::MuteMenu(!self.mute_menu))
            }
            Message::MuteMenu(v) => {
                self.mute_hover = None;
                if let Some(id) = self.popup.filter(|_| v != self.mute_menu) {
                    self.tray_focus = None;
                    self.mute_menu = v;
                    return self.resize_tray(id);
                }
            }
            Message::Mute(minutes) => {
                self.muted = minutes != 0;
                self.mute_until =
                    (minutes > 0).then(|| chrono::Local::now().timestamp() + minutes * 60);
                self.runtime.wake(self.muted, self.mute_until);
                return self.dismiss();
            }
            Message::MuteTomorrow => {
                self.muted = true;
                self.mute_until = next_local_midnight(chrono::Local::now());
                self.runtime.wake(self.muted, self.mute_until);
                return self.dismiss();
            }
            Message::Startup(on) => match platform::host::registration(Some(on)) {
                Ok(reg) => {
                    self.startup = reg.enabled;
                    self.startup_blocked = reg.blocked_by_windows;
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            },
            Message::Runtime(event) => {
                use runtime::Event;
                match event {
                    Event::Activate(target) => {
                        if self.gesture.is_some() {
                            return Task::none();
                        }
                        if self.editor.is_none()
                            && !self.session.pending
                            && self
                                .runtime
                                .prompt
                                .as_ref()
                                .is_some_and(|p| Some(p.target) == target)
                        {
                            return self.update(Message::PlanWeek);
                        }
                        return self.update(Message::Open);
                    }
                    Event::Unmuted => {
                        if self
                            .mute_until
                            .is_none_or(|t| t > chrono::Local::now().timestamp())
                        {
                            return Task::none();
                        }
                        self.runtime.wake(false, None);
                        self.muted = false;
                        self.mute_until = None;
                    }
                    Event::Error(e) | Event::Finished(Err(e)) => self.error = Some(e),
                    Event::Finished(Ok(())) => {
                        if self.planning_target() {
                            self.planning = false;
                            self.copy_hover = false;
                            self.grid.preview(vec![], false);
                        }
                        self.runtime.prompt = None;
                        self.runtime.wake(self.muted, self.mute_until);
                    }
                    Event::Plan(prompt) => {
                        // A new banner changes the canvas origin. Hold it off
                        // until release, then let the user open the target week.
                        if self.gesture.is_some() {
                            self.runtime.deferred = Some(prompt);
                            return Task::none();
                        }
                        let open = prompt.as_ref().is_some_and(|p| {
                            p.open
                                && self
                                    .runtime
                                    .prompt
                                    .as_ref()
                                    .is_none_or(|old| !old.open || old.target != p.target)
                        });
                        self.runtime.prompt = prompt;
                        if open && self.editor.is_none() && !self.session.pending {
                            return self.update(Message::PlanWeek);
                        }
                    }
                }
            }
            Message::PlanWeek => {
                if let Some(p) = self.runtime.prompt.as_ref() {
                    self.planning = true;
                    self.copy_focus = false;
                    self.grid.week = p.target * DAY;
                    self.grid.refresh(&self.session.data.schedule);
                    return self.update(Message::Open);
                }
            }
            Message::FinishPlan(snooze) => return self.runtime.finish(&self.session, snooze),
            Message::Tick => {
                self.grid.now = now();
                if let Some(id) = self.popup {
                    let height = self.tray_height();
                    if self.popup_height != height {
                        self.popup_height = height;
                        return self.resize_tray(id);
                    }
                }
            }
            _ => {}
        }
        Task::none()
    }
}
