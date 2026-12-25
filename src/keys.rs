mod navigation;

use super::{App, Message, Panel};
use crate::editor::Selection;
use dawkly_core::calendar::DAY;
use iced::{
    keyboard,
    keyboard::{key::Named, Key::Named as K},
    Task,
};

impl App {
    fn editor_shortcut(&self, e: &crate::editor::Editor, c: &str) -> Option<Message> {
        use crate::editor::{
            datetime::{calendar, Target},
            transfer::Input,
            Field,
        };
        use dawkly_core::{
            calendar::Transfer,
            workspace::{recurrence::Unit, AlertMode::*},
        };
        let digit = || c.parse::<usize>().ok()?.checked_sub(1);
        let saved = || self.grid.first_selected().is_some_and(|b| !b.standalone());
        Some(match (e.panel, c) {
            (Panel::Export, "f") => calendar(&e.start, Target::From, self.grid.week / DAY),
            (Panel::Export, "t") => calendar(&e.end, Target::Through, self.grid.week / DAY + 6),
            (Panel::Export, "n") => Message::Remember(!e.remember),
            (Panel::Transfer, "c") => Message::Target(Input::Mode(Transfer::Copy)),
            (Panel::Transfer, "m") => Message::Target(Input::Mode(Transfer::Move)),
            (Panel::Transfer, "d") => calendar(
                &e.transfer.as_ref()?.date,
                Target::Destination,
                e.range.0 / DAY,
            ),
            (Panel::Repeat, "d") => Message::Field(Field::Unit(Unit::Days)),
            (Panel::Repeat, "w") => Message::Field(Field::Unit(Unit::Weeks)),
            (Panel::Repeat, "u") => calendar(&e.until, Target::Until, e.range.0 / DAY + 28),
            (Panel::Repeat, "n") => Message::Field(Field::Until(String::new())),
            (Panel::Repeat, _) if e.repeat.as_ref()?.unit == Unit::Weeks => {
                let day =
                    crate::editor::planning::weekdays(self.session.first_day()).nth(digit()?)?;
                Message::Field(Field::Day(day as i64))
            }
            (Panel::Color | Panel::Alerts, "a") if saved() => {
                Message::Field(Field::Across(!e.across))
            }
            (Panel::Details | Panel::Time | Panel::Color | Panel::Alerts, "r") if saved() => {
                Message::Remember(!e.remember)
            }
            (Panel::Color, _) => {
                Message::Field(Field::Color(crate::COLORS.get(digit()?)?.to_string()))
            }
            (Panel::Alerts, "b" | "e" | "s") => {
                let (key, value) = match c {
                    "b" => ("before", &e.alerts.before),
                    "s" => ("start", &e.alerts.start),
                    _ => ("end", &e.alerts.end),
                };
                Message::Field(Field::Alert(
                    key,
                    match value {
                        Default => Both,
                        Both => Popup,
                        Popup => Sound,
                        Sound => Off,
                        Off => Default,
                    },
                ))
            }
            _ => return None,
        })
    }
    pub(super) fn key(
        &mut self,
        key: keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let shift = modifiers.shift();
        if self.planning && self.editor.is_none() && self.popup.is_none() {
            if let Some(task) = self.planning_key(&key, modifiers) {
                return task;
            }
        }
        if modifiers.alt() && self.editor.is_none() && self.popup.is_none() {
            return match key {
                keyboard::Key::Character(ref c) if c.eq_ignore_ascii_case("e") => {
                    self.open_editor(Panel::Edit, None)
                }
                K(Named::PageUp) => self.update(Message::Week(-1)),
                K(Named::PageDown) => self.update(Message::Week(1)),
                K(Named::Home) => self.update(Message::Week(0)),
                _ => Task::none(),
            };
        }
        if self.popup.is_some() {
            return self.tray_key(key, shift);
        }
        if self.editor.is_some() {
            return self.editor_key(key, modifiers);
        }
        self.timetable_key(key, modifiers)
    }

    fn planning_key(
        &mut self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Option<Task<Message>> {
        let shift = modifiers.shift();
        let ctrl = modifiers.control();
        if *key == K(Named::Escape) && self.copy_preview_active() {
            self.copy_hover = false;
            self.shift = false;
            self.preview_previous();
            return Some(Task::none());
        }
        if !self.copy_focus
            && *key == K(Named::Tab)
            && !ctrl
            && self.grid.current().is_none()
            && self.grid.slot.is_none()
        {
            self.copy_focus = true;
            self.shift = shift;
            self.preview_previous();
            return Some(Task::none());
        }
        if self.copy_focus && matches!(*key, K(Named::Enter | Named::Space)) && !ctrl {
            self.shift = shift;
            return Some(self.update(Message::QuickCopy));
        }
        if self.copy_focus
            && matches!(
                *key,
                K(Named::Tab
                    | Named::Home
                    | Named::End
                    | Named::ArrowDown
                    | Named::ArrowUp
                    | Named::ArrowLeft
                    | Named::ArrowRight
                    | Named::Escape)
            )
        {
            self.copy_focus = false;
            self.preview_previous();
        }
        None
    }

    fn editor_key(&mut self, key: keyboard::Key, modifiers: keyboard::Modifiers) -> Task<Message> {
        let shift = modifiers.shift();
        let ctrl = modifiers.control();
        if let Some(task) = self.editor_popup_key(&key) {
            return task;
        }
        if let Some(task) = self.editor_shortcut_key(&key, modifiers) {
            return task;
        }
        let Some(panel) = self.editor.as_ref().map(|e| e.panel) else {
            return Task::none();
        };
        if panel == Panel::CopyWeek
            && !ctrl
            && matches!(key, K(Named::Tab | Named::Space | Named::Enter))
        {
            return self.copy_week_key(&key, shift);
        }
        if !ctrl {
            if let Some(task) = self.menu_key(&key, shift) {
                return task;
            }
        }
        if key == K(Named::Tab) && panel != Panel::Note {
            return if shift {
                iced::widget::operation::focus_previous()
            } else {
                iced::widget::operation::focus_next()
            };
        }
        if !ctrl {
            if let Some(task) = self.reaction_strip_key(&key) {
                return task;
            }
            if matches!(panel, Panel::Menu | Panel::More) {
                let shortcut = match key.as_ref() {
                    keyboard::Key::Character(c) => Some(c),
                    K(Named::Delete) => Some("Delete"),
                    _ => None,
                };
                if let Some(msg) = shortcut.and_then(|s| self.block_shortcut(s)) {
                    return self.update(msg);
                }
            }
        }
        if key == K(Named::Escape) {
            return self.update(Message::Cancel);
        }
        Task::none()
    }

    fn editor_popup_key(&mut self, key: &keyboard::Key) -> Option<Task<Message>> {
        let e = self.editor.as_ref()?;
        if e.reactions_open || e.hsv.is_some() {
            return Some(if *key == K(Named::Escape) {
                self.update(Message::Cancel)
            } else {
                Task::none()
            });
        }
        if e.icons_open {
            return Some(if *key == K(Named::Escape) {
                self.update(Message::Field(crate::editor::Field::ToggleIcons))
            } else {
                Task::none()
            });
        }
        if let Some(p) = e.picker {
            if let K(k) = *key {
                if let Some(m) = p.key(k) {
                    return Some(self.update(m));
                }
            }
            return Some(Task::none());
        }
        None
    }

    fn editor_shortcut_key(
        &mut self,
        key: &keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Option<Task<Message>> {
        let shift = modifiers.shift();
        let ctrl = modifiers.control();
        let e = self.editor.as_ref()?;
        if modifiers.alt() && !ctrl {
            if let keyboard::Key::Character(c) = key.as_ref() {
                if let Some(msg) = self.editor_shortcut(e, c) {
                    return Some(self.update(msg));
                }
            }
        }
        if ctrl && e.panel == Panel::Settings {
            match key.as_ref() {
                keyboard::Key::Character(",") => return Some(self.update(Message::Cancel)),
                keyboard::Key::Character("z" | "Z") => {
                    return Some(self.update(Message::History(shift)))
                }
                keyboard::Key::Character("y" | "Y") => {
                    return Some(self.update(Message::History(true)))
                }
                _ => {}
            }
        }
        if ctrl
            && *key == K(Named::Enter)
            && matches!(
                e.panel,
                Panel::Time
                    | Panel::Details
                    | Panel::Transfer
                    | Panel::Color
                    | Panel::Alerts
                    | Panel::Repeat
                    | Panel::CopyWeek
                    | Panel::Activity
                    | Panel::Note
                    | Panel::Export
                    | Panel::Import
            )
        {
            return Some(self.save_editor());
        }
        if matches!(e.panel, Panel::Details | Panel::Create)
            && matches!(e.choice, Selection::Typing)
            && matches!(*key, K(Named::Tab | Named::ArrowDown | Named::ArrowUp))
        {
            return Some(self.picker_key(
                true,
                *key == K(Named::ArrowUp) || (shift && *key == K(Named::Tab)),
            ));
        }
        None
    }

    fn copy_week_key(&mut self, key: &keyboard::Key, shift: bool) -> Task<Message> {
        let Some(e) = self.editor.as_ref() else {
            return Task::none();
        };
        let menu_focus = e.menu_focus;
        let controls = self.copy_controls(e);
        let n = controls.len();
        if *key == K(Named::Tab) {
            let next = if shift {
                menu_focus.map_or(n - 1, |i| (i + n - 1) % n)
            } else {
                menu_focus.map_or(0, |i| (i + 1) % n)
            };
            if let Some(e) = self.editor.as_mut() {
                e.menu_focus = Some(next);
            }
        } else if let Some(i) = menu_focus {
            if let Some((_, msg)) = controls.into_iter().nth(i) {
                return self.update(msg);
            }
        }
        Task::none()
    }

    fn menu_key(&mut self, key: &keyboard::Key, shift: bool) -> Option<Task<Message>> {
        let e = self.editor.as_ref()?;
        if !matches!(
            e.panel,
            Panel::Menu | Panel::More | Panel::Slot | Panel::Edit
        ) {
            return None;
        }
        let panel = e.panel;
        let menu_focus = e.menu_focus;
        if matches!(
            *key,
            K(Named::ArrowDown | Named::ArrowUp | Named::Tab | Named::Home | Named::End)
        ) {
            let n = self.menu_targets(panel).len();
            if n == 0 {
                return Some(Task::none());
            }
            let up = *key == K(Named::ArrowUp) || (shift && *key == K(Named::Tab));
            let focus = match *key {
                K(Named::Home) => 0,
                K(Named::End) => n - 1,
                _ if up => menu_focus.map_or(n - 1, |i| (i + n - 1) % n),
                _ => menu_focus.map_or(0, |i| (i + 1) % n),
            };
            if let Some(e) = self.editor.as_mut() {
                e.marked = None;
                e.menu_focus = Some(focus);
            }
            return Some(Task::none());
        }
        if panel == Panel::More && matches!(*key, K(Named::ArrowLeft | Named::Escape)) {
            let trigger = self.menu_targets(Panel::Menu).len().checked_sub(1);
            if let Some(e) = self.editor.as_mut() {
                e.panel = Panel::Menu;
                e.more_target = None;
                e.more_delay = None;
                e.marked = None;
                e.menu_focus = trigger;
            }
            return Some(Task::none());
        }
        if panel == Panel::Menu
            && *key == K(Named::ArrowRight)
            && menu_focus.is_some_and(|i| {
                matches!(
                    self.menu_targets(Panel::Menu).get(i),
                    Some((_, _, Message::Panel(Panel::More)))
                )
            })
        {
            return Some(self.update(Message::Panel(Panel::More)));
        }
        if let (Some(i), K(Named::Enter | Named::Space)) = (menu_focus, key) {
            if let Some((_, _, msg)) = self.menu_targets(panel).into_iter().nth(i) {
                if matches!(msg, Message::History(redo) if !self.session.available(redo, false)) {
                    return Some(Task::none());
                }
                return Some(self.update(msg));
            }
        }
        None
    }

    fn reaction_strip_key(&mut self, key: &keyboard::Key) -> Option<Task<Message>> {
        let e = self.editor.as_ref()?;
        if !matches!(e.panel, Panel::Menu | Panel::More) || self.grid.selected.len() != 1 {
            return None;
        }
        let panel = e.panel;
        let marked = e.marked;
        match key.as_ref() {
            keyboard::Key::Character("g" | "G") | K(Named::ArrowLeft | Named::ArrowRight) => {
                if crate::editor::settings::hidden(&self.session.data.preferences, "reactions")
                    != (panel == Panel::More)
                {
                    return Some(self.open_editor(Panel::Emoji, None));
                }
                let step = if *key == K(Named::ArrowLeft) { 6 } else { 1 };
                let index = marked.map_or(0, |i| (i + step) % 7);
                if let Some(e) = self.editor.as_mut() {
                    e.marked = Some(index);
                    e.menu_focus = None;
                }
                Some(Task::none())
            }
            K(Named::Space | Named::Enter) => {
                let index = marked?;
                let quick = self.session.data.schedule.ranked_reactions();
                let msg = quick.get(index).map_or(Message::Panel(Panel::Emoji), |s| {
                    Message::React((*s).into())
                });
                Some(self.update(msg))
            }
            _ => None,
        }
    }

    fn timetable_key(
        &mut self,
        key: keyboard::Key,
        modifiers: keyboard::Modifiers,
    ) -> Task<Message> {
        let shift = modifiers.shift();
        let ctrl = modifiers.control();
        match key.as_ref() {
            keyboard::Key::Character("=" | "+") if ctrl => {
                self.grid.viewport = self.grid.viewport.step(1, 0.5)
            }
            keyboard::Key::Character("-") if ctrl => {
                self.grid.viewport = self.grid.viewport.step(-1, 0.5)
            }
            keyboard::Key::Character("0") if ctrl => self.grid.viewport = Default::default(),
            keyboard::Key::Character("m" | "M") if ctrl && shift => {
                return self.open_editor(Panel::Transfer, None)
            }
            keyboard::Key::Character("p" | "P") if ctrl && shift => {
                return self.open_editor(Panel::Stats, None)
            }
            keyboard::Key::Character("a" | "A") if ctrl && shift => {
                return self.open_editor(Panel::Suggestions, None)
            }
            keyboard::Key::Character(",") if ctrl => {
                return self.open_editor(Panel::Settings, None)
            }
            keyboard::Key::Character("/") if ctrl => return self.open_editor(Panel::Help, None),
            K(Named::F2) if self.grid.selected.len() == 1 => {
                return self.open_editor(Panel::Time, None)
            }
            K(Named::ContextMenu | Named::F10) if shift || key == K(Named::ContextMenu) => {
                if let Some(i) = self.grid.current() {
                    return self.update(Message::Context(i));
                }
                return self.update(Message::Slot(self.grid.creation_slot(), true));
            }
            K(Named::Enter | Named::Space) if !shift && !ctrl => {
                if let Some(i) = self.grid.current() {
                    self.grid.selected = vec![i];
                    if key == K(Named::Enter) {
                        return self.open_editor(Panel::Details, None);
                    }
                } else {
                    self.grid.slot = Some(self.grid.creation_slot());
                    return self.update(Message::AddHere);
                }
            }
            keyboard::Key::Character("z" | "Z") if ctrl => return self.session.navigate(shift),
            keyboard::Key::Character("y") if ctrl => return self.session.navigate(true),
            keyboard::Key::Character("c") if ctrl => return self.update(Message::Copy),
            keyboard::Key::Character("v") if ctrl => return self.apply(Message::Paste),
            keyboard::Key::Character("d") if ctrl => return self.apply(Message::Duplicate),
            keyboard::Key::Character("n") if ctrl && !self.grid.selected.is_empty() => {
                let i = self.grid.selected[0];
                let day = self.grid.segment_start(i).div_euclid(DAY) * DAY;
                self.grid.corner = Some(crate::timetable::Corner(i, day));
                return self.open_editor(Panel::Note, None);
            }
            keyboard::Key::Character("l" | "L") if !ctrl && !shift => {
                if let Some(url) = self
                    .grid
                    .current()
                    .and_then(|i| crate::platform::links::first(&self.grid.blocks[i]))
                {
                    return self.update(Message::Link(url));
                }
            }
            K(Named::Delete) => return self.apply(Message::Delete),

            K(Named::ArrowRight) if ctrl => return self.update(Message::Week(1)),
            K(Named::ArrowLeft) if ctrl => return self.update(Message::Week(-1)),
            K(Named::Home) if ctrl => return self.update(Message::Week(0)),
            K(Named::Space) if ctrl => self.grid.toggle_focus(),
            K(
                n @ (Named::ArrowUp
                | Named::ArrowDown
                | Named::ArrowLeft
                | Named::ArrowRight
                | Named::Home
                | Named::End
                | Named::Tab),
            ) => self.grid.navigate(n, shift, ctrl),
            K(Named::Escape) => {
                self.grid.slot = None;
                self.grid.focus = None;
                self.grid.segment = None;
                self.grid.selected.clear();
            }
            _ => {}
        }
        Task::none()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::timetable::Grid;
    #[test]
    fn horizontal_uses_nearest_time_and_ctrl_moves_focus_independently() {
        let mut s = dawkly_core::workspace::Schedule::default();
        for (i, start) in [600, 2 * DAY + 240, 2 * DAY + 570, 2 * DAY + 700]
            .into_iter()
            .enumerate()
        {
            s.put(serde_json::from_value(serde_json::json!({"id":i.to_string(),"activityId":"a","color":"#777777","start":start,"end":start+60})).unwrap());
        }
        let mut grid = Grid::new(&s, 0, 0, 15);
        grid.navigate(Named::Home, false, false);
        grid.navigate(Named::ArrowRight, false, false);
        assert_eq!(grid.selected, [2]);
        grid.navigate(Named::ArrowUp, false, true);
        assert_eq!(grid.selected, [2]);
        grid.toggle_focus();
        assert_eq!(grid.selected, [2, 1]);
        grid.navigate(Named::ArrowLeft, false, false);
        assert_eq!(grid.selected, [0]);
        grid.navigate(Named::ArrowUp, false, false);
        assert_eq!(grid.selected, [0]);
    }

    #[test]
    fn empty_day_uses_today_visible_top_or_explicit_slot() {
        let mut g = Grid::new(&Default::default(), 0, DAY * 3 + 130, 15);
        assert_eq!(g.creation_slot(), DAY * 3 + 480);
        g.restore_view((2., 720));
        assert_eq!(g.creation_slot(), DAY * 3 + 360);
        g.slot = Some(DAY + 105);
        assert_eq!(g.creation_slot(), DAY + 105);
    }

    #[test]
    fn overnight_focus_moves_by_visible_day() {
        use dawkly_core::workspace::{Block, Schedule};
        let mut data = Schedule::default();
        for (id, start, end) in [("night", DAY - 60, DAY + 60), ("next", DAY + 75, DAY + 90)] {
            data.put(Block::titled(
                id.into(),
                id.into(),
                "#347660".into(),
                start,
                end,
            ));
        }
        let mut g = Grid::new(&data, 0, 0, 15);
        g.navigate(Named::Home, false, false);
        g.navigate(Named::ArrowRight, false, false);
        // From 23:00 the later interval is closer than the midnight slice.
        assert_eq!(g.selected, [1]);
        g.navigate(Named::ArrowUp, false, false);
        assert_eq!(g.segment_start(g.current().unwrap()), DAY);
        g.navigate(Named::ArrowDown, false, false);
        assert_eq!(g.selected, [1]);
        g.navigate(Named::ArrowLeft, false, false);
        assert_eq!(g.segment_start(g.current().unwrap()), DAY - 60);
        g.navigate(Named::Tab, false, false);
        assert_eq!(g.selected, [1]);
    }
}
