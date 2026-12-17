use super::{timetable::Grid, App, Message, Panel};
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
        let ctrl = modifiers.control();
        if self.planning && self.editor.is_none() && self.popup.is_none() {
            if key == K(Named::Escape) && self.copy_preview_active() {
                self.copy_hover = false;
                self.shift = false;
                self.preview_previous();
                return Task::none();
            }
            if !self.copy_focus
                && key == K(Named::Tab)
                && !ctrl
                && self.grid.current().is_none()
                && self.grid.slot.is_none()
            {
                self.copy_focus = true;
                self.shift = shift;
                self.preview_previous();
                return Task::none();
            }
            if self.copy_focus && matches!(key, K(Named::Enter | Named::Space)) && !ctrl {
                self.shift = shift;
                return self.update(Message::QuickCopy);
            }
            if self.copy_focus
                && matches!(
                    key,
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
        if let Some(e) = &self.editor {
            if e.reactions_open || e.hsv.is_some() {
                return if key == K(Named::Escape) {
                    self.update(Message::Cancel)
                } else {
                    Task::none()
                };
            }
            if e.icons_open {
                return if key == K(Named::Escape) {
                    self.update(Message::Field(crate::editor::Field::ToggleIcons))
                } else {
                    Task::none()
                };
            }
            if let Some(p) = e.picker {
                if let K(k) = key {
                    if let Some(m) = p.key(k) {
                        return self.update(m);
                    }
                }
                return Task::none();
            }
            if modifiers.alt() && !ctrl {
                if let keyboard::Key::Character(c) = key.as_ref() {
                    if let Some(msg) = self.editor_shortcut(e, c) {
                        return self.update(msg);
                    }
                }
            }
            if ctrl && e.panel == Panel::Settings {
                match key.as_ref() {
                    keyboard::Key::Character(",") => return self.update(Message::Cancel),
                    keyboard::Key::Character("z" | "Z") => {
                        return self.update(Message::History(shift))
                    }
                    keyboard::Key::Character("y" | "Y") => {
                        return self.update(Message::History(true))
                    }
                    _ => {}
                }
            }
            if ctrl
                && key == K(Named::Enter)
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
                return self.save_editor();
            }
            if matches!(e.panel, Panel::Details | Panel::Create)
                && matches!(e.choice, Selection::Typing)
                && matches!(key, K(Named::Tab | Named::ArrowDown | Named::ArrowUp))
            {
                return self.picker_key(
                    true,
                    key == K(Named::ArrowUp) || (shift && key == K(Named::Tab)),
                );
            }
            if e.panel == Panel::CopyWeek
                && !ctrl
                && matches!(key, K(Named::Tab | Named::Space | Named::Enter))
            {
                let controls = self.copy_controls(e);
                let n = controls.len();
                if key == K(Named::Tab) {
                    let next = if shift {
                        e.menu_focus.map_or(n - 1, |i| (i + n - 1) % n)
                    } else {
                        e.menu_focus.map_or(0, |i| (i + 1) % n)
                    };
                    self.editor.as_mut().unwrap().menu_focus = Some(next);
                } else if let Some(i) = e.menu_focus {
                    if let Some((_, msg)) = controls.into_iter().nth(i) {
                        return self.update(msg);
                    }
                }
                return Task::none();
            }
            if !ctrl
                && matches!(
                    e.panel,
                    Panel::Menu | Panel::More | Panel::Slot | Panel::Edit
                )
            {
                if matches!(
                    key,
                    K(Named::ArrowDown | Named::ArrowUp | Named::Tab | Named::Home | Named::End)
                ) {
                    let n = self.menu_targets(e.panel).len();
                    if n == 0 {
                        return Task::none();
                    }
                    let up = key == K(Named::ArrowUp) || (shift && key == K(Named::Tab));
                    let focus = match key {
                        K(Named::Home) => 0,
                        K(Named::End) => n - 1,
                        _ if up => e.menu_focus.map_or(n - 1, |i| (i + n - 1) % n),
                        _ => e.menu_focus.map_or(0, |i| (i + 1) % n),
                    };
                    let e = self.editor.as_mut().unwrap();
                    e.marked = None;
                    e.menu_focus = Some(focus);
                    return Task::none();
                }
                if e.panel == Panel::More && matches!(key, K(Named::ArrowLeft | Named::Escape)) {
                    let trigger = self.menu_targets(Panel::Menu).len().checked_sub(1);
                    let e = self.editor.as_mut().unwrap();
                    e.panel = Panel::Menu;
                    e.more_target = None;
                    e.more_delay = None;
                    e.marked = None;
                    e.menu_focus = trigger;
                    return Task::none();
                }
                if e.panel == Panel::Menu
                    && key == K(Named::ArrowRight)
                    && e.menu_focus.is_some_and(|i| {
                        matches!(
                            self.menu_targets(Panel::Menu).get(i),
                            Some((_, _, Message::Panel(Panel::More)))
                        )
                    })
                {
                    return self.update(Message::Panel(Panel::More));
                }
                if let (Some(i), K(Named::Enter | Named::Space)) = (e.menu_focus, &key) {
                    if let Some((_, _, msg)) = self.menu_targets(e.panel).into_iter().nth(i) {
                        if matches!(msg,Message::History(redo) if !self.session.available(redo,false))
                        {
                            return Task::none();
                        }
                        return self.update(msg);
                    }
                }
            }
            if key == K(Named::Tab) && e.panel != Panel::Note {
                return if shift {
                    iced::widget::operation::focus_previous()
                } else {
                    iced::widget::operation::focus_next()
                };
            }
            if matches!(e.panel, Panel::Menu | Panel::More)
                && self.grid.selected.len() == 1
                && !ctrl
            {
                match key.as_ref() {
                    keyboard::Key::Character("g" | "G")
                    | K(Named::ArrowLeft | Named::ArrowRight) => {
                        if crate::editor::settings::hidden(
                            &self.session.data.preferences,
                            "reactions",
                        ) != (e.panel == Panel::More)
                        {
                            return self.open_editor(Panel::Emoji, None);
                        }
                        let step = if key == K(Named::ArrowLeft) { 6 } else { 1 };
                        let index = e.marked.map_or(0, |i| (i + step) % 7);
                        let e = self.editor.as_mut().unwrap();
                        e.marked = Some(index);
                        e.menu_focus = None;
                        return Task::none();
                    }
                    K(Named::Space | Named::Enter) if e.marked.is_some() => {
                        let index = e.marked.unwrap();
                        let quick = self.session.data.schedule.ranked_reactions();
                        let msg = quick.get(index).map_or(Message::Panel(Panel::Emoji), |s| {
                            Message::React((*s).into())
                        });
                        return self.update(msg);
                    }
                    _ => {}
                }
            }
            if matches!(e.panel, Panel::Menu | Panel::More) && !ctrl {
                let shortcut = match key.as_ref() {
                    keyboard::Key::Character(c) => Some(c),
                    K(Named::Delete) => Some("Delete"),
                    _ => None,
                };
                if let Some(msg) = shortcut.and_then(|s| self.block_shortcut(s)) {
                    return self.update(msg);
                }
            }
            if key == K(Named::Escape) {
                return self.update(Message::Cancel);
            }
            return Task::none();
        }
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
impl Grid {
    fn creation_slot(&self) -> i64 {
        if let Some(t) = self.slot {
            return t;
        }
        let day = if (self.week..self.week + dawkly_core::calendar::WEEK).contains(&self.now) {
            self.now.div_euclid(DAY) * DAY
        } else {
            self.week
        };
        let minute = if self.viewport.zoom() == 1. {
            480
        } else {
            let top = self.scale.minute_at(self.viewport.day(0.));
            ((top / self.snap as f64).ceil() as i64 * self.snap).min(DAY - self.snap)
        };
        day + minute
    }
    fn current(&self) -> Option<usize> {
        self.focus.or_else(|| self.selected.first().copied())
    }
    fn toggle_focus(&mut self) {
        let Some(i) = self.current() else { return };
        self.focus = Some(i);
        if self.selected.contains(&i) {
            self.selected.retain(|&n| n != i);
        } else {
            self.selected.push(i);
        }
    }
    pub fn segment_start(&self, i: usize) -> i64 {
        let b = &self.blocks[i];
        self.segment
            .filter(|&day| b.start < day + DAY && day < b.end)
            .unwrap_or(self.week)
            .max(b.start)
    }
    fn navigate(&mut self, key: Named, shift: bool, ctrl: bool) {
        let back = key == Named::ArrowUp || key == Named::ArrowLeft || (shift && key == Named::Tab);
        let horizontal = matches!(key, Named::ArrowLeft | Named::ArrowRight);
        let current = self.current().map(|i| (self.segment_start(i), i));
        let at = current.map(|p| p.0).or(self.slot);
        // Match the visible day slices, including continuations from last week.
        let mut rows = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let mut t = b.start.max(self.week);
            while t < b.end.min(self.week + 7 * DAY) {
                rows.push((t, i));
                t = (t.div_euclid(DAY) + 1) * DAY;
            }
        }
        rows.sort_unstable();
        if rows.is_empty() {
            let t = self.creation_slot();
            let delta = match key {
                Named::ArrowRight => DAY,
                Named::ArrowLeft => -DAY,
                Named::ArrowUp => -self.snap,
                Named::ArrowDown => self.snap,
                _ => 0,
            };
            self.slot = Some(if (self.week..self.week + 7 * DAY).contains(&(t + delta)) {
                t + delta
            } else {
                t
            });
            return;
        }
        let target = match (key, at) {
            (Named::Home, _) => rows.first(),
            (Named::End, _) => rows.last(),
            (_, Some(t)) if horizontal => {
                let day = t.div_euclid(DAY);
                rows.iter()
                    .filter(|&&(s, _)| {
                        if back {
                            s.div_euclid(DAY) < day
                        } else {
                            s.div_euclid(DAY) > day
                        }
                    })
                    .min_by_key(|&&(s, i)| {
                        let d = s.div_euclid(DAY);
                        let probe = d * DAY + t.rem_euclid(DAY);
                        let end = self.blocks[i].end.min((d + 1) * DAY);
                        let gap = if (s..end).contains(&probe) {
                            -1
                        } else {
                            (probe - s).abs().min((probe - end).abs())
                        };
                        ((d - day).abs(), gap, i)
                    })
            }
            _ => {
                let pos = current.and_then(|p| rows.binary_search(&p).ok());
                let n = rows.len();
                (1..=n).find_map(|step| {
                    let j = if back {
                        (pos.unwrap_or(0) + n - step) % n
                    } else {
                        (pos.unwrap_or(n - 1) + step) % n
                    };
                    if key != Named::Tab && pos.is_some_and(|p| if back { j >= p } else { j <= p })
                    {
                        return None;
                    }
                    (Some(rows[j].1) != self.current()).then_some(&rows[j])
                })
            }
        };
        let Some(&(at, i)) = target else { return };
        self.segment = Some(at.div_euclid(DAY) * DAY);
        self.slot = None;
        self.focus = Some(i);
        if !ctrl {
            self.selected = vec![i];
        }
        let start = at.rem_euclid(DAY);
        let y = self.viewport.screen(self.scale.fraction_at(start));
        if !(0.0..=0.9).contains(&y) {
            self.viewport = self.viewport.scroll(y - 0.25);
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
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
