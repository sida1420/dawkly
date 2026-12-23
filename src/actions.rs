use super::{
    now,
    session::{id, Change},
    timetable::{DropPlan, Grid},
    App, CloseIntent, Editor, Message, Panel, COLORS,
};
use crate::editor::{planning, Field, Selection};
use crate::Preference;
use chrono::Local;
use dawkly_core::activity::{BlockChange, DurationScope};
use dawkly_core::{
    calendar::DAY,
    workspace::{Block, Schedule},
};
use iced::Task;
use std::sync::Arc;

pub(crate) enum DeferredCommand {
    Save(Task<Message>),
    Proceed(Message),
}

enum DirectSave {
    Empty,
    Drop(DropPlan),
    Export(i64, i64, bool),
    Preference(Preference),
    Restore,
}

enum SaveOutcome {
    Commit(Change, Option<String>, Vec<String>),
    Cancel,
    None,
}

impl App {
    pub fn planning_time(&self) -> String {
        let time = self.session.data.preferences["planningTime"]
            .as_str()
            .unwrap_or("18:00");
        self.grid
            .time(dawkly_core::calendar::clock_minutes(time).unwrap_or(18 * 60))
    }

    pub(crate) fn clear_copy_preview(&mut self) {
        if self.copy_hover || self.copy_focus {
            self.copy_focus = false;
            self.copy_hover = false;
            self.preview_previous();
        }
    }

    pub(crate) fn reject(&mut self, error: &str) -> Task<Message> {
        self.error = Some(error.into());
        Task::none()
    }

    pub(crate) fn finish_reset(&mut self) -> Task<Message> {
        self.grid.viewport = Default::default();
        self.open_editor(Panel::Settings, None)
    }

    pub(crate) fn finish_deferred_close(&mut self) -> Option<Task<Message>> {
        self.closing.take().map(|intent| self.request_close(intent))
    }

    pub(crate) fn abort_pending_close(&mut self, error: Option<String>) {
        self.closing = None;
        if let Some(e) = &mut self.editor {
            e.after_description = None;
            e.close_on_save = false;
        }
        if let Some(error) = error {
            self.error = Some(error);
        }
    }

    pub(crate) fn flush_inline_before_close(
        &mut self,
        intent: CloseIntent,
    ) -> Result<Task<Message>, CloseIntent> {
        if self
            .editor
            .as_ref()
            .is_some_and(|e| matches!(e.panel, Panel::Note | Panel::MenuDescription))
        {
            let save = self.save_editor();
            if self.session.pending {
                self.closing = Some(intent);
                return Ok(save);
            }
        }
        Err(intent)
    }

    pub(crate) fn flush_description_before(&mut self, next: Message) -> DeferredCommand {
        let Some(editor) = self
            .editor
            .as_mut()
            .filter(|e| e.panel == Panel::MenuDescription)
        else {
            return DeferredCommand::Proceed(next);
        };
        if editor.written
            && self.grid.first_selected().is_some_and(|b| {
                b.profile.description.as_deref().unwrap_or_default() != editor.description.text()
            })
        {
            editor.after_description = Some(next);
            return DeferredCommand::Save(self.save_editor());
        }
        editor.panel = Panel::Menu;
        DeferredCommand::Proceed(next)
    }

    pub(crate) fn close_settings(&mut self) -> Task<Message> {
        if self
            .editor
            .as_ref()
            .is_some_and(|e| e.planning_time != self.planning_time())
        {
            let save = self.save_editor();
            if !self.session.pending && self.error.is_none() {
                self.cancel();
            } else if self.session.pending {
                if let Some(e) = &mut self.editor {
                    e.close_on_save = true;
                }
            }
            return save;
        }
        self.close_panel();
        Task::none()
    }

    pub fn open_editor(&mut self, panel: Panel, range: Option<(i64, i64)>) -> Task<Message> {
        if self.grid.color_preview.take().is_some() {
            self.grid.clear_render_data()
        }
        self.error = None;
        self.grid.hot = None;
        self.clear_copy_preview();
        self.archive = None;
        let b = self.grid.first_selected();
        let mut e = Editor::new(
            panel,
            range
                .or_else(|| b.map(|b| (b.start, b.end)))
                .unwrap_or_default(),
        );
        if !self.fill_block_editor(&mut e, panel) || !self.init_panel_editor(&mut e, panel) {
            return Task::none();
        }
        e.anchor = self.editor_anchor(panel, e.range.0);
        self.editor = Some(e);
        self.focus_editor(panel)
    }

    fn fill_block_editor(&self, e: &mut Editor, panel: Panel) -> bool {
        if !matches!(
            panel,
            Panel::Details
                | Panel::Time
                | Panel::Color
                | Panel::MenuDescription
                | Panel::Note
                | Panel::Alerts
                | Panel::Repeat
        ) {
            return true;
        }
        let Some(b) = self.grid.first_selected() else {
            return panel == Panel::Details;
        };
        e.fill(b, self.grid.name(b));
        e.icon = self
            .session
            .data
            .schedule
            .activity(&b.activity_id)
            .and_then(|a| a.profile.icon.clone())
            .or_else(|| b.profile.icon.clone());
        if panel == Panel::Time {
            e.start = self.grid.time(b.start.rem_euclid(DAY));
            e.end = self.grid.time(b.end.rem_euclid(DAY));
        }
        if panel == Panel::Repeat {
            e.set_repeat(b, self.session.data.schedule.repeat_settings(b), &self.grid);
        }
        true
    }

    fn init_panel_editor(&self, e: &mut Editor, panel: Panel) -> bool {
        match panel {
            Panel::Settings => e.planning_time = self.planning_time(),
            Panel::Export => {
                e.from_settings = self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.panel == Panel::Settings);
                e.start = planning::date(self.grid.week / DAY);
                e.end = planning::date(self.grid.week / DAY + 6);
            }
            Panel::Transfer => {
                if self.grid.selected.is_empty() {
                    return false;
                }
                e.transfer = Some(crate::editor::transfer::Draft::new(
                    self.grid
                        .selected
                        .iter()
                        .map(|&i| self.grid.blocks[i].clone())
                        .collect(),
                ));
                if let Some(t) = &mut e.transfer {
                    t.time = self.grid.time(e.range.0.rem_euclid(DAY))
                }
                e.original_week = Some(self.grid.week);
            }
            Panel::Import => e.original_week = Some(self.grid.week),
            _ => {}
        }
        true
    }

    fn editor_anchor(&self, panel: Panel, range_start: i64) -> Option<iced::Rectangle> {
        if !matches!(
            panel,
            Panel::Menu
                | Panel::MenuDescription
                | Panel::More
                | Panel::Create
                | Panel::Emoji
                | Panel::Details
                | Panel::Time
                | Panel::Color
                | Panel::Alerts
                | Panel::Repeat
                | Panel::Transfer
        ) {
            return None;
        }
        if panel == Panel::Create {
            self.grid.anchor(range_start)
        } else {
            self.editor
                .as_ref()
                .and_then(|previous| previous.anchor)
                .or_else(|| {
                    self.grid
                        .selected
                        .first()
                        .and_then(|&i| self.grid.anchor(self.grid.segment_start(i)))
                })
        }
    }

    fn focus_editor(&mut self, panel: Panel) -> Task<Message> {
        match panel {
            Panel::CopyWeek => {
                self.refresh_copy();
                Task::none()
            }
            Panel::Repeat => {
                self.refresh_repeat();
                Task::none()
            }
            Panel::Create => {
                self.preview_choice();
                iced::widget::operation::focus("activity")
            }
            Panel::Details | Panel::Emoji => iced::widget::operation::focus("activity")
                .chain(iced::widget::operation::select_all("activity")),
            Panel::MenuDescription => iced::widget::operation::focus("description"),
            Panel::Note => iced::widget::operation::focus("note"),
            Panel::Transfer => iced::widget::operation::focus("target-time"),
            Panel::Time => iced::widget::operation::focus("start"),
            _ => Task::none(),
        }
    }

    pub fn close_panel(&mut self) {
        let parent = self.editor.as_mut().and_then(|e| e.analysis.take());
        self.cancel();
        self.editor = parent.map(|e| *e);
    }

    pub fn cancel(&mut self) {
        if let Some(week) = self.editor.as_ref().and_then(|e| e.original_week) {
            self.grid.week = week;
            self.grid.refresh(&self.session.data.schedule);
            if let Some(draft) = self.editor.as_ref().and_then(|e| e.transfer.as_ref()) {
                self.grid.selected = draft
                    .source_ids()
                    .filter_map(|id| self.grid.blocks.iter().position(|b| b.id == id))
                    .collect();
                self.grid.focus = self.grid.selected.first().copied();
            }
        }
        self.select_after_save.clear();
        self.import = None;
        self.grid.corner = None;
        self.grid.preview(vec![], false);
        if self.grid.color_preview.take().is_some() {
            self.grid.clear_render_data()
        }
        self.library_query.clear();
        self.show_archived = false;
        self.editor = None;
        self.error = None;
        self.archive = None;
        self.last = None;
    }

    pub fn field(&mut self, f: Field) {
        let Some(e) = &mut self.editor else { return };
        match f {
            Field::PlanningTime(s) => e.planning_time = s,
            Field::Slider(key, value) => e.slider = Some((key, value)),
            Field::EmojiCategory(index) => {
                e.emoji_category = index;
                e.emoji_page = 0;
                if e.icons_open {
                    e.icon_query.clear()
                } else {
                    e.name.clear()
                }
            }
            Field::EmojiPage(delta) => {
                e.emoji_page = e.emoji_page.saturating_add_signed(delta as isize)
            }
            Field::Color(s) => {
                e.color = s;
                e.hsv = None;
            }
            Field::Hex(s) => e.set_custom(s),
            Field::Hsv(h, s) => {
                e.hsv = Some(h);
                e.color = s;
            }
            Field::CustomColor => {
                e.icons_open = false;
                if e.hsv.is_some() {
                    e.hsv = None
                } else {
                    e.set_custom(e.color.clone())
                }
            }
            Field::Across(v) => e.across = v,
            Field::Sound(s) => e.alerts.sound = s,
            Field::Duration(s) => e.duration = s,
            Field::ToggleIcons => {
                e.hsv = None;
                e.icons_open = !e.icons_open;
                e.icon_query.clear();
                e.emoji_page = 0;
            }
            Field::IconQuery(query) => {
                e.icon_query = query;
                e.emoji_page = 0;
            }
            Field::Icon(icon) => {
                e.icons_open = false;
                e.icon = (!icon.is_empty()).then_some(icon);
            }
            Field::Alert(key, choice) => {
                let mode = match key {
                    "before" => &mut e.alerts.before,
                    "start" => &mut e.alerts.start,
                    _ => &mut e.alerts.end,
                };
                *mode = choice;
            }
            Field::CopyDay(i) => e.days[i] = !e.days[i],
            Field::CopyActivity(id) => {
                if e.excluded.contains(&id) {
                    e.excluded.retain(|v| v != &id);
                } else {
                    e.excluded.push(id)
                }
            }
            Field::Interval(s) => e.every = s,
            Field::RepeatDays(s) => e.repeat_days = s,
            Field::Until(s) => e.until = s,
            Field::Day(day) => {
                if let Some(r) = &mut e.repeat {
                    if r.weekdays.contains(&day) {
                        r.weekdays.retain(|d| *d != day);
                    } else {
                        r.weekdays.push(day);
                        r.weekdays.sort_unstable();
                    }
                }
            }
            Field::Unit(unit) => {
                if let Some(r) = &mut e.repeat {
                    r.unit = unit;
                    if r.weekdays.is_empty() {
                        r.weekdays
                            .push((e.range.0.div_euclid(DAY) + 4).rem_euclid(7));
                    }
                }
            }
        }
        match e.panel {
            Panel::Color => {
                self.grid.color_preview =
                    crate::editor::color::hex(&e.color).map(|c| (c, e.across));
                self.grid.clear_render_data();
            }
            Panel::CopyWeek => self.refresh_copy(),
            Panel::Repeat => self.refresh_repeat(),
            _ => {}
        }
    }

    pub fn save_editor(&mut self) -> Task<Message> {
        let Some(e) = self.editor.as_ref() else {
            return Task::none();
        };
        if let Some(result) = self.save_direct_action(e) {
            return match result {
                Ok(DirectSave::Empty) => Task::none(),
                Ok(DirectSave::Drop(plan)) => self.apply(Message::Drop(plan)),
                Ok(DirectSave::Export(a, b, remember)) => {
                    self.pick_file(crate::files::FileAction::Export(a, b, remember))
                }
                Ok(DirectSave::Preference(pref)) => self.apply(Message::Preference(pref)),
                Ok(DirectSave::Restore) => self.restore_archive(),
                Err(err) => self.reject(err),
            };
        }
        let description = e.description.text();
        let color = crate::editor::color::hex(&e.color);
        let mut next = self.session.data.clone();
        let old = self.grid.first_selected().cloned();
        match self.apply_editor_schedule(e, &mut next.schedule, old, description, color) {
            Ok(SaveOutcome::Commit(change, choice, select)) => {
                if let Some(c) = choice {
                    self.session.choice = Some(c);
                }
                if !select.is_empty() {
                    self.select_after_save = select;
                }
                self.session.commit(next, change)
            }
            Ok(SaveOutcome::Cancel) => {
                self.cancel();
                Task::none()
            }
            Ok(SaveOutcome::None) => Task::none(),
            Err(err) => self.reject(err),
        }
    }

    fn save_direct_action(&self, e: &Editor) -> Option<Result<DirectSave, &'static str>> {
        if let Some(draft) = &e.transfer {
            if self.grid.ghosts.is_empty() {
                return Some(Ok(DirectSave::Empty));
            }
            return Some(Ok(DirectSave::Drop(DropPlan::Transfer(
                draft.mode,
                self.grid.ghosts.clone(),
            ))));
        }
        match e.panel {
            Panel::Export => {
                let (Some(a), Some(b)) = (planning::day(&e.start), planning::day(&e.end)) else {
                    return Some(Err("Use YYYY-MM-DD dates."));
                };
                if a > b {
                    return Some(Err("End date must follow the start date."));
                }
                Some(Ok(DirectSave::Export(a, b, e.remember)))
            }
            Panel::Settings => {
                let Some(t) =
                    dawkly_core::calendar::clock_minutes(&e.planning_time).filter(|&t| t < DAY)
                else {
                    return Some(Err("Enter a valid time."));
                };
                Some(Ok(DirectSave::Preference(Preference::Set(
                    "planningTime",
                    crate::timetable::clock(t).into(),
                ))))
            }
            Panel::Reset => Some(Ok(DirectSave::Preference(Preference::Reset))),
            Panel::Restore => Some(Ok(DirectSave::Restore)),
            _ => None,
        }
    }

    fn apply_editor_schedule(
        &self,
        e: &Editor,
        s: &mut Schedule,
        old: Option<Block>,
        description: String,
        color: Option<String>,
    ) -> Result<SaveOutcome, &'static str> {
        let mut choice = None;
        let mut select = Vec::new();
        match e.panel {
            Panel::Create | Panel::Details => {
                let range = match &e.choice {
                    Selection::Saved(key) | Selection::Restore(key) => {
                        let activity = s.activities.iter().find(|a| a.id == *key);
                        self.draft_range(e, activity)
                    }
                    _ => self.draft_range(e, None),
                };
                let (picked, block_id) =
                    save_block_details(e, &self.grid, s, old, description, range)?;
                choice = picked;
                select = vec![block_id];
            }
            Panel::MenuDescription => {
                if description.encode_utf16().count() > 500 {
                    return Err("Use up to 500 characters for the description.");
                }
                if let Some(mut b) = old {
                    if !e.written
                        || b.profile.description.as_deref().unwrap_or_default() == description
                    {
                        return Ok(SaveOutcome::Cancel);
                    }
                    b.set_description(description);
                    s.put(b);
                }
            }
            Panel::Note => {
                if let Some(mut b) = old {
                    let note = e.note.text().trim().to_owned();
                    b.profile.note = (!note.is_empty()).then_some(note);
                    s.put(b);
                }
            }
            Panel::Time => {
                if let Some(b) = old {
                    let Some((a, z)) = e.interval() else {
                        return Err("Enter two different times.");
                    };
                    let scope = if e.remember {
                        DurationScope::Default
                    } else {
                        DurationScope::Block
                    };
                    s.resize(b, a, z, scope);
                }
            }
            Panel::Alerts | Panel::Color => {
                let change = if e.panel == Panel::Alerts {
                    BlockChange::Alerts(e.alerts.clone())
                } else {
                    let Some(color) = color else {
                        return Err("Enter a 3- or 6-digit hex color.");
                    };
                    BlockChange::Color(color)
                };
                if let Some(b) = old {
                    s.change_block(&b, change, e.across.then_some(self.grid.week), e.remember);
                }
            }
            Panel::Activity => {
                let Some(color) = color else {
                    return Err("Enter a 3- or 6-digit hex color.");
                };
                save_activity_edit(e, s, color, description)?;
            }
            Panel::Repeat => {
                let Some(plan) = self.repeat_plan(e) else {
                    return Err("No future occurrences.");
                };
                s.save_repeat(plan, id);
            }
            Panel::Import => {
                let Some(plan) = &self.import else {
                    return Ok(SaveOutcome::None);
                };
                *s = plan.schedule.clone();
            }
            Panel::CopyWeek => s.blocks.extend(self.grid.ghosts.clone()),
            _ => return Ok(SaveOutcome::None),
        }
        let change = if e.panel == Panel::Activity {
            Change::Library
        } else {
            Change::Edit
        };
        Ok(SaveOutcome::Commit(change, choice, select))
    }

    fn restore_archive(&mut self) -> Task<Message> {
        let Some((_, archive)) = self.archive.clone() else {
            return Task::none();
        };
        let store = self.session.store.clone();
        self.session.pending = true;
        Task::perform(
            tokio::task::spawn_blocking(move || {
                let mut store = store
                    .lock()
                    .map_err(|_| String::from("Workspace lock poisoned."))?;
                archive
                    .restore(&mut store)
                    .map(|r| Arc::new(r.workspace))
                    .map_err(|e| e.to_string())
            }),
            |res| Message::Saved(Change::Restore, res.unwrap_or_else(|e| Err(e.to_string()))),
        )
    }

    fn apply_paste(&mut self, s: &mut Schedule) -> Result<bool, &'static str> {
        let Some(slot) = self.grid.slot else {
            return Ok(false);
        };
        let Some(anchor) = self.clipboard.iter().map(|b| b.start).min() else {
            return Ok(false);
        };
        if self
            .clipboard
            .iter()
            .any(|b| !b.standalone() && !s.activities.iter().any(|a| a.id == b.activity_id))
        {
            self.clipboard.clear();
            return Err("The copied activity is no longer available.");
        }
        let delta = slot - anchor;
        let copies: Vec<_> = self
            .clipboard
            .iter()
            .map(|b| b.independent_copy(id()).shifted(delta))
            .collect();
        if copies
            .iter()
            .any(|b| b.start < -10_000_000 || b.end > 100_000_000)
        {
            return Err("That time is out of range.");
        }
        self.select_after_save = copies.iter().map(|b| b.id.clone()).collect();
        s.blocks.extend(copies);
        Ok(true)
    }

    pub fn apply(&mut self, msg: Message) -> Task<Message> {
        let mut next = self.session.data.clone();
        let s = &mut next.schedule;
        let first = self.grid.first_selected().cloned();
        let mut change = Change::Edit;
        match msg {
            Message::QuickCopy => {
                let blocks = self.previous_week_blocks();
                if blocks.is_empty() {
                    self.grid.preview(vec![], false);
                    return Task::none();
                }
                s.blocks.extend(blocks);
            }
            Message::Delete => {
                for &i in &self.grid.selected {
                    s.remove_block(&self.grid.blocks[i]);
                }
            }
            Message::Paste => match self.apply_paste(s) {
                Ok(true) => {}
                Ok(false) => return Task::none(),
                Err(err) => return self.reject(err),
            },
            Message::Duplicate => {
                for &i in &self.grid.selected {
                    let b = &self.grid.blocks[i];
                    let copy = b.independent_copy(id());
                    self.select_after_save.push(copy.id.clone());
                    s.blocks.push(copy);
                }
            }
            Message::Library(key, remove) => {
                change = Change::Library;
                if remove {
                    s.remove_saved_activity(&key, now());
                } else if let Some(a) = s.activities.iter_mut().find(|a| a.id == key) {
                    a.profile.archived = if a.profile.archived == Some(true) {
                        None
                    } else {
                        Some(true)
                    };
                }
            }
            Message::React(value) => {
                use unicode_segmentation::UnicodeSegmentation;
                let value = value.trim();
                if value.graphemes(true).count() != 1 {
                    return self.reject("Choose one emoji.");
                }
                if let Some(b) = first {
                    if let Err(error) = s.react(b, value, Local::now().timestamp_millis()) {
                        return self.reject(error);
                    }
                }
            }
            Message::BreakRepeat(series) => s.break_repeat(&series, now()),
            Message::Drop(DropPlan::Transfer(op, blocks)) => {
                let n = crate::timetable::transfer_selection(op, blocks.len());
                for (index, mut b) in blocks.into_iter().enumerate() {
                    if op == dawkly_core::calendar::Transfer::Copy {
                        b.id = id();
                    }
                    if index < n {
                        self.select_after_save.push(b.id.clone())
                    }
                    s.put(b);
                }
            }
            Message::Drop(DropPlan::Resize(i, start, end)) => {
                self.select_after_save = vec![self.grid.blocks[i].id.clone()];
                s.resize(self.grid.blocks[i].clone(), start, end, DurationScope::Last);
            }
            Message::Preference(value) => {
                value.apply(&mut next.preferences);
                if next.preferences == self.session.data.preferences {
                    if self
                        .editor
                        .as_ref()
                        .is_some_and(|e| e.panel == Panel::Reset)
                    {
                        return self.finish_reset();
                    }
                    self.error = None;
                    return Task::none();
                }
                change = Change::Preferences;
            }
            _ => return Task::none(),
        }
        self.session.commit(next, change)
    }
}

fn save_block_details(
    e: &Editor,
    grid: &Grid,
    s: &mut Schedule,
    old: Option<Block>,
    description: String,
    range: (i64, i64),
) -> Result<(Option<String>, String), &'static str> {
    let name = e.name.trim();
    if name.is_empty() {
        return Err("Enter a title.");
    }
    let creating = e.panel == Panel::Create;
    let choice = match &e.choice {
        Selection::Saved(id) | Selection::Restore(id) => Some(id.as_str()),
        Selection::Create | Selection::Typing | Selection::NewActivity => None,
    };
    if name.encode_utf16().count() > 60 || description.encode_utf16().count() > 500 {
        return Err("Use up to 60 characters for the name and 500 for the description.");
    }
    let matching = if matches!(e.choice, Selection::NewActivity) {
        let activity = dawkly_core::workspace::Activity {
            id: id(),
            name: name.into(),
            color: old
                .as_ref()
                .map(|b| b.color.clone())
                .unwrap_or_else(|| COLORS[s.activities.len() % COLORS.len()].into()),
            profile: Default::default(),
        };
        s.save_activity(activity)?;
        Some(s.activities.len() - 1)
    } else {
        choice.and_then(|key| s.activities.iter().position(|a| a.id == key))
    };
    let mut picked_choice = None;
    let b = if let Some(index) = matching {
        let a = &mut s.activities[index];
        if !creating {
            a.profile.icon = e.icon.clone()
        }
        let mut b = old.unwrap_or_else(|| Block::for_activity(id(), a, range.0, range.1));
        b.change_activity(
            a,
            (e.written || matches!(e.choice, Selection::NewActivity) && !description.is_empty())
                .then_some(description),
        );
        if matches!(e.choice, Selection::Restore(_)) {
            a.profile.archived = None;
        }
        if e.remember && a.profile.removed_from_library != Some(true) {
            a.profile.description = b.profile.description.clone();
        }
        if creating && grid.slot.is_none() {
            a.profile.last_duration = Some((b.end - b.start) as u32);
        }
        if creating
            || grid
                .first_selected()
                .is_some_and(|selected| selected.activity_id != b.activity_id)
        {
            picked_choice = Some(dawkly_core::activity::name_key(&s.activities[index].name));
            let selected = s.activities.remove(index);
            s.activities.insert(0, selected);
        }
        b
    } else {
        let mut b = old.unwrap_or_else(|| {
            Block::titled(
                id(),
                name.into(),
                COLORS[s.activities.len() % COLORS.len()].into(),
                range.0,
                range.1,
            )
        });
        b.activity_id.clear();
        b.profile.title = Some(name.into());
        b.profile.icon = e.icon.clone();
        if e.written {
            b.set_description(description);
        }
        b
    };
    let block_id = b.id.clone();
    s.put(b);
    Ok((picked_choice, block_id))
}

fn save_activity_edit(
    e: &Editor,
    s: &mut Schedule,
    color: String,
    description: String,
) -> Result<(), &'static str> {
    let Some(mut a) = e.activity.clone() else {
        return Ok(());
    };
    a.name = e.name.clone();
    a.color = color;
    a.profile.icon = e.icon.clone();
    a.profile.description = (!description.is_empty()).then(|| description.clone());
    if description.encode_utf16().count() > 500 {
        return Err("Use up to 500 characters.");
    }
    if a.profile.alerts.is_some() || e.alerts != Default::default() {
        a.profile.alerts = Some(e.alerts.clone());
    }
    a.profile.default_duration = if e.duration.is_empty() {
        None
    } else {
        let Ok(d) = e.duration.parse() else {
            return Err("Enter a duration in minutes.");
        };
        Some(d)
    };
    s.save_activity(a)
}
