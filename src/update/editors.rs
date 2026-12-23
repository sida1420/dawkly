use crate::{editor::Selection, App, Message, Panel};
use iced::Task;
use std::time::Instant;

impl App {
    pub(super) fn double_click(&mut self, target: crate::timetable::ClickTarget) -> bool {
        if self
            .last
            .take()
            .is_some_and(|(prev, t)| prev == target && t.elapsed().as_millis() < 480)
        {
            return true;
        }
        self.last = Some((target, Instant::now()));
        false
    }

    pub(super) fn handle_editor(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::MenuSize(size) => {
                if let Some(e) = &mut self.editor {
                    e.menu_size = size;
                }
            }
            Message::MoreHover(target, inside) => {
                if let Some(e) = self
                    .editor
                    .as_mut()
                    .filter(|e| matches!(e.panel, Panel::Menu | Panel::More))
                {
                    // An overlay may receive enter before the trigger receives exit.
                    if !inside && e.more_target != Some(target) {
                        return Task::none();
                    }
                    e.more_target = inside.then_some(target);
                    e.more_delay = None;
                    if !e.reactions_open && inside != (e.panel == Panel::More) {
                        let token = Instant::now();
                        e.more_delay = Some(token);
                        return Task::perform(
                            tokio::time::sleep(std::time::Duration::from_millis(180)),
                            move |()| Message::MoreDelay(token, inside),
                        );
                    }
                }
            }
            Message::MoreDelay(token, open) => {
                if let Some(e) = self.editor.as_mut().filter(|e| e.more_delay == Some(token)) {
                    e.more_delay = None;
                    e.panel = if open { Panel::More } else { Panel::Menu };
                    e.menu_focus = None;
                    e.marked = None;
                }
            }
            Message::Panel(Panel::More)
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| matches!(e.panel, Panel::Menu | Panel::More)) =>
            {
                let e = self.editor.as_mut().unwrap();
                e.more_delay = None;
                e.panel = Panel::More;
                e.marked = None;
                e.menu_focus = None;
            }
            Message::Panel(Panel::Emoji)
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| matches!(e.panel, Panel::Menu | Panel::More)) =>
            {
                let e = self.editor.as_mut().unwrap();
                e.more_delay = None;
                e.reactions_open = !e.reactions_open;
                if e.reactions_open {
                    return iced::widget::operation::focus("activity");
                }
            }
            Message::Panel(panel) => return self.open_editor(panel, None),
            Message::HighlightChoice(i) => {
                if let Some(e) = self.editor.as_mut().filter(|e| {
                    matches!(e.panel, Panel::Details | Panel::Create)
                        && matches!(e.choice, Selection::Typing)
                }) {
                    e.marked = Some(i);
                    self.preview_choice();
                }
            }
            Message::ConfirmChoice => return self.picker_key(false, false),
            Message::Activity(key) => return self.edit_activity(key),
            Message::CommitSlider => {
                if let Some((key, value)) = self.editor.as_mut().and_then(|e| e.slider.take()) {
                    if self.session.data.preferences[key].as_u64() != Some(value as u64) {
                        return self.apply(Message::Preference(crate::Preference::Set(
                            key,
                            value.into(),
                        )));
                    }
                }
            }
            Message::Picker(input) => return self.picker_input(input),
            Message::Field(crate::editor::Field::ToggleIcons) => {
                self.field(crate::editor::Field::ToggleIcons);
                if self.editor.as_ref().is_some_and(|e| e.icons_open) {
                    return iced::widget::operation::focus("icon-search");
                }
            }
            Message::Field(field) => self.field(field),
            Message::Target(input) => self.change_target(input),
            Message::PreviewBreak(id) => {
                let panel = self.editor.as_ref().map(|e| e.panel);
                if matches!(panel, Some(Panel::Suggestions | Panel::Repeat)) {
                    if let Some(id) = id {
                        let removed = self.session.data.schedule.break_removals(
                            &id,
                            &self.grid.blocks,
                            crate::now(),
                        );
                        self.grid.preview_break(id, removed);
                    } else if panel == Some(Panel::Repeat) {
                        self.refresh_repeat();
                    } else {
                        self.grid.preview(Vec::new(), false);
                    }
                }
            }
            Message::Suggest(id) => return self.suggest(id),
            Message::SettingsTab(tab) => {
                if self.settings_tab != tab {
                    self.settings_tab = tab;
                    if let Some(e) = &mut self.editor {
                        e.sound_rename = None;
                    }
                    return iced::widget::operation::scroll_to(
                        "settings-page",
                        iced::widget::scrollable::AbsoluteOffset { x: 0., y: 0. },
                    );
                }
            }
            Message::ShowArchived(show) => self.show_archived = show,
            Message::LibraryQuery(query) => self.library_query = query,
            Message::AddHere => {
                if let Some(t) = self.grid.slot {
                    return self.open_editor(Panel::Create, Some((t, t + 60)));
                }
            }
            Message::Copy => {
                if !self.grid.selected.is_empty() {
                    self.clipboard = self
                        .grid
                        .selected
                        .iter()
                        .map(|&i| self.grid.blocks[i].clone())
                        .collect();
                    self.cancel();
                }
            }
            Message::Context(i) => {
                self.grid.slot = None;
                if let Some(index) = self.grid.selected.iter().position(|&n| n == i) {
                    self.grid.selected.swap(0, index);
                } else {
                    self.grid.selected = vec![i]
                }
                return self.open_editor(Panel::Menu, None);
            }
            Message::Select(i, part) => {
                self.grid.slot = None;
                self.grid.selected = vec![i];
                if self.double_click(crate::timetable::ClickTarget::Card(i, part)) {
                    use crate::timetable::CardPart;
                    if part == CardPart::Time {
                        return self.open_editor(Panel::Time, None);
                    }
                    let open = self.open_editor(Panel::Details, None);
                    return if part == CardPart::Description {
                        iced::widget::operation::focus("description")
                    } else {
                        open
                    };
                }
            }
            Message::Cancel
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.reactions_open || e.hsv.is_some()) =>
            {
                let e = self.editor.as_mut().unwrap();
                e.reactions_open = false;
                e.hsv = None;
            }
            Message::Cancel if self.editor.as_ref().is_some_and(|e| e.icons_open) => {
                self.field(crate::editor::Field::ToggleIcons);
            }
            Message::Cancel if self.editor.as_ref().is_some_and(|e| e.picker.is_some()) => {
                return self.picker_input(crate::editor::datetime::Input::Cancel)
            }
            Message::Cancel => match self.editor.as_ref().map(|e| e.panel) {
                Some(Panel::Settings) => return self.close_settings(),
                Some(Panel::Activity | Panel::Remove) => {
                    return self.open_editor(Panel::Settings, None)
                }
                Some(Panel::Export) if self.editor.as_ref().is_some_and(|e| !e.from_settings) => {
                    self.cancel()
                }
                Some(Panel::Reset | Panel::Restore | Panel::Export) => {
                    return self.open_editor(Panel::Settings, None)
                }
                Some(Panel::MenuDescription) => return self.open_editor(Panel::Menu, None),
                _ => self.close_panel(),
            },
            Message::Remove(key) => {
                let _ = self.open_editor(Panel::Remove, None);
                if let Some(e) = &mut self.editor {
                    e.activity = self.session.data.schedule.activity(&key).cloned();
                }
            }
            Message::Save => return self.save_editor(),
            Message::History(redo) => {
                let library = self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.panel == Panel::Settings);
                if self.session.available(redo, library) {
                    return self.session.navigate(redo);
                }
            }
            Message::Delete
            | Message::Paste
            | Message::Duplicate
            | Message::React(_)
            | Message::Library(..)
            | Message::BreakRepeat(_)
            | Message::Preference(_) => return self.apply(msg),
            other => {
                if let Some(e) = &mut self.editor {
                    match other {
                        Message::Edit(action) => e.note.perform(action),
                        Message::Name(name) => {
                            e.icons_open = false;
                            e.marked = None;
                            e.emoji_page = 0;
                            e.name = name;
                            e.choice = Selection::Typing;
                            self.archive = None;
                            let choosing = matches!(e.panel, Panel::Details | Panel::Create);
                            self.preview_choice();
                            if choosing {
                                return crate::editor::picker::reveal_choice(0);
                            }
                            return Task::none();
                        }
                        Message::UseTitle | Message::CreateActivity => {
                            e.marked = None;
                            e.choice = if matches!(other, Message::CreateActivity) {
                                Selection::NewActivity
                            } else {
                                Selection::Create
                            };
                            if e.panel == Panel::Create {
                                return self.save_editor();
                            }
                            return iced::widget::operation::focus("description");
                        }
                        Message::Choose(id) => {
                            if let Some(a) = self.session.data.schedule.activity(&id) {
                                e.marked = None;
                                e.name = a.name.clone();
                                e.icon = a.profile.icon.clone();
                                e.choice = if a.profile.archived == Some(true) {
                                    Selection::Restore(id)
                                } else {
                                    Selection::Saved(id)
                                };
                                if e.panel == Panel::Create {
                                    return self.save_editor();
                                }
                                if !e.written
                                    && !self
                                        .grid
                                        .first_selected()
                                        .is_some_and(|b| b.has_custom_description())
                                {
                                    e.description = iced::widget::text_editor::Content::with_text(
                                        a.profile.description.as_deref().unwrap_or(""),
                                    );
                                }
                                return iced::widget::operation::focus("description");
                            }
                        }
                        Message::Description(s) => {
                            e.written |= s.is_edit();
                            e.description.perform(s);
                        }
                        Message::Remember(v) => e.remember = v,
                        Message::Start(v) => e.start = v,
                        Message::End(v) => e.end = v,
                        _ => {}
                    }
                    if e.panel == Panel::Repeat {
                        self.refresh_repeat();
                    }
                }
            }
        }
        Task::none()
    }
}
