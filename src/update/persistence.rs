use crate::{platform, runtime, snap, App, Message, Panel};
use dawkly_core::calendar::DAY;
use iced::Task;
use std::sync::Arc;

impl App {
    fn open_link(&self, url: url::Url) -> Task<Message> {
        let handle = self.handle;
        Task::perform(
            tokio::task::spawn_blocking(move || platform::links::open(handle, &url)),
            |result| match result.unwrap_or_else(|err| Err(err.to_string())) {
                Ok(()) => Message::Ignore,
                Err(e) => Message::Runtime(runtime::Event::Error(e)),
            },
        )
    }

    fn mutate_sound<F>(&mut self, id_str: String, deleted: bool, op: F) -> Task<Message>
    where
        F: FnOnce(
                &mut dawkly_core::workspace::Store,
                i64,
            ) -> Result<Option<dawkly_core::workspace::Workspace>, String>
            + Send
            + 'static,
    {
        let Some(id) = id_str.strip_prefix("custom:").and_then(|s| s.parse().ok()) else {
            self.error = Some("Unknown sound.".into());
            return Task::none();
        };
        let store = self.session.store.clone();
        let deleted_id = deleted.then_some(id_str);
        self.session.pending = true;
        Task::perform(
            tokio::task::spawn_blocking(move || op(&mut store.lock().unwrap(), id)),
            move |res| {
                Message::SoundMutated(deleted_id, res.unwrap_or_else(|e| Err(e.to_string())))
            },
        )
    }

    pub(super) fn handle_persistence(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::PreviewSound(sound) => {
                let store = self.session.store.clone();
                let volume = self.session.data.preferences["reminderVolume"]
                    .as_u64()
                    .unwrap_or(60);
                return Task::perform(
                    tokio::task::spawn_blocking(move || {
                        runtime::play(&store, &sound, volume as u8)
                    }),
                    |result| match result.unwrap_or_else(|err| Err(err.to_string())) {
                        Ok(()) => Message::Ignore,
                        Err(e) => Message::Runtime(runtime::Event::Error(e)),
                    },
                );
            }
            Message::SoundRenameStart(target) => {
                if let Some(e) = &mut self.editor {
                    e.sound_rename = target;
                }
                self.error = None;
            }
            Message::SoundRenameInput(name) => {
                if let Some((_, draft)) = self.editor.as_mut().and_then(|e| e.sound_rename.as_mut())
                {
                    *draft = name;
                }
            }
            Message::SoundRenameCommit => {
                let Some((id_str, draft)) = self
                    .editor
                    .as_ref()
                    .and_then(|e| e.sound_rename.as_ref())
                    .cloned()
                else {
                    return Task::none();
                };
                return self.mutate_sound(id_str, false, move |s, id| {
                    s.rename_sound(id, draft)
                        .map(|()| None)
                        .map_err(|e| e.to_string())
                });
            }
            Message::SoundDelete(id_str) => {
                return self.mutate_sound(id_str, true, |s, id| {
                    s.delete_sound(id).map(Some).map_err(|e| e.to_string())
                });
            }
            Message::SoundMutated(deleted_id, result) => {
                self.session.pending = false;
                match result {
                    Ok(maybe_workspace) => {
                        if let (Some(sound_id), Some(ws)) = (deleted_id, maybe_workspace) {
                            self.session.history.scrub_sound(&sound_id);
                            for b in &mut self.clipboard {
                                if let Some(alerts) = &mut b.profile.alerts {
                                    if alerts.sound == sound_id {
                                        alerts.sound = "default".into();
                                    }
                                }
                            }
                            self.session.data = ws;
                            self.grid.refresh(&self.session.data.schedule);
                            if self
                                .editor
                                .as_ref()
                                .and_then(|e| e.sound_rename.as_ref())
                                .is_some_and(|(id, _)| id == &sound_id)
                            {
                                self.editor.as_mut().unwrap().sound_rename = None;
                            }
                        } else if let Some(e) = &mut self.editor {
                            e.sound_rename = None;
                        }
                        self.reload_sounds();
                        self.error = None;
                        if let Some(task) = self.finish_deferred_close() {
                            return task;
                        }
                    }
                    Err(error) => self.abort_pending_close(Some(error)),
                }
            }
            Message::Saved(change, result) => {
                self.session.pending = false;
                match result {
                    Ok(data) => {
                        let old_first = self.session.first_day();
                        let mut selected = std::mem::take(&mut self.select_after_save);
                        if selected.is_empty() && !matches!(change, crate::session::Change::Restore)
                        {
                            selected = self
                                .grid
                                .selected
                                .iter()
                                .map(|&i| self.grid.blocks[i].id.clone())
                                .collect();
                        }
                        self.session.accept(change, Arc::unwrap_or_clone(data));
                        if old_first != self.session.first_day() {
                            self.grid.week = crate::session::week_start(
                                self.grid.week + 3 * DAY,
                                self.session.first_day(),
                            );
                        }
                        // Keep the scale stationary through timetable edits.
                        if matches!(
                            change,
                            crate::session::Change::Preferences | crate::session::Change::Restore
                        ) {
                            self.sync_caption();
                            self.grid
                                .configure(&self.session.data, self.session.current_week());
                        }
                        self.grid.snap = snap(&self.session.data);
                        self.grid.refresh(&self.session.data.schedule);
                        self.grid.selected = selected
                            .into_iter()
                            .filter_map(|id| self.grid.blocks.iter().position(|b| b.id == id))
                            .collect();
                        let panel = self.editor.as_ref().map(|e| e.panel);
                        if matches!(change, crate::session::Change::Restore) {
                            self.reload_sounds();
                            self.clipboard.clear();
                            self.archive = None;
                            self.planning = false;
                        }
                        if matches!(panel, Some(Panel::Import | Panel::Transfer)) {
                            if let Some(e) = &mut self.editor {
                                e.original_week = None;
                            }
                        }
                        if let Some(command) = self
                            .editor
                            .as_mut()
                            .and_then(|e| e.after_description.take())
                        {
                            self.runtime.wake(self.muted, self.mute_until);
                            self.editor.as_mut().unwrap().panel = Panel::Menu;
                            if let Some(task) = self.finish_deferred_close() {
                                return task;
                            }
                            return self.update(command);
                        }
                        if matches!(panel, Some(Panel::Activity | Panel::Remove)) {
                            let _ = self.open_editor(Panel::Settings, None);
                        } else if panel == Some(Panel::Settings) {
                            if self.editor.as_ref().is_some_and(|e| e.close_on_save) {
                                self.cancel();
                            } else {
                                if let Some(e) = &mut self.editor {
                                    if let Some(t) =
                                        dawkly_core::calendar::clock_minutes(&e.planning_time)
                                    {
                                        e.planning_time = self.grid.time(t);
                                    }
                                }
                                self.error = None;
                            }
                        } else if panel == Some(Panel::Reset) {
                            let _ = self.finish_reset();
                        } else if panel != Some(Panel::Suggestions)
                            && !matches!(change, crate::session::Change::Preferences)
                        {
                            self.close_panel();
                        } else {
                            self.error = None;
                        }
                        self.runtime.wake(self.muted, self.mute_until);
                        if let Some(task) = self.finish_deferred_close() {
                            return task;
                        }
                    }
                    Err(error) => {
                        self.session.choice = None;
                        if self.editor.is_none() {
                            self.grid.drag_preview(None);
                        }
                        self.select_after_save.clear();
                        self.abort_pending_close(Some(error));
                    }
                }
            }
            Message::File(op) => return self.pick_file(op),
            Message::FileDone(result) => {
                self.session.pending = false;
                match result {
                    Ok(crate::files::Outcome::Cancel) => self.abort_pending_close(None),
                    Ok(outcome) => {
                        if let Some(task) = self.finish_deferred_close() {
                            return task;
                        }
                        self.file_result(outcome);
                    }
                    Err(error) => self.abort_pending_close(Some(error)),
                }
            }
            Message::Link(url) => {
                self.cancel();
                return self.open_link(url);
            }
            Message::TrayLink(url) => return self.dismiss().chain(self.open_link(url)),
            Message::Folder => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg(&self.session.folder)
                    .spawn()
                {
                    self.error = Some(e.to_string())
                }
            }
            _ => unreachable!(),
        }
        Task::none()
    }
}
