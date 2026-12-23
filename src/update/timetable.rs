use crate::{now, App, Message, Panel};
use dawkly_core::calendar::WEEK;
use iced::Task;

impl App {
    pub(super) fn finish_gesture(&mut self) {
        self.gesture = None;
        if let Some(prompt) = self.runtime.deferred.take() {
            self.runtime.prompt = prompt;
        }
    }

    fn handle_hover(
        &mut self,
        hot: Option<crate::timetable::Corner>,
        corner: Option<crate::timetable::Corner>,
    ) {
        self.grid.hot = hot;
        self.grid.corner = corner;
        if corner.is_some()
            || hot.is_none()
            || self
                .grid
                .hovered_link
                .as_ref()
                .is_some_and(|l| hot.is_some_and(|c| c.0 != l.card))
        {
            self.grid.hovered_link = None;
        }
    }

    fn handle_week_step(&mut self, step: i32) {
        self.copy_focus = false;
        self.copy_hover = false;
        self.cancel();
        self.planning = false;
        let current = self.session.current_week();
        if self.grid.scale_week != current {
            self.grid.configure(&self.session.data, current);
        }
        self.grid.week = if step == 0 {
            self.grid.now = now();
            current
        } else {
            (self.grid.week + step as i64 * WEEK)
                .clamp(current - 5200 * WEEK, current + 5200 * WEEK)
        };
        self.grid.refresh(&self.session.data.schedule);
    }

    fn handle_corner_edit(
        &mut self,
        key: crate::timetable::Corner,
        reaction: bool,
    ) -> Task<Message> {
        if !self.double_click(crate::timetable::ClickTarget::Corner(key, reaction)) {
            return Task::none();
        }
        self.grid.slot = None;
        self.grid.selected = vec![key.0];
        self.grid.corner = (!reaction).then_some(key);
        self.open_editor(if reaction { Panel::Emoji } else { Panel::Note }, None)
    }

    fn handle_planning_toggle(&mut self) -> Task<Message> {
        self.cancel();
        if self.planning && self.planning_target() {
            return self.update(Message::FinishPlan(false));
        }
        self.copy_hover = false;
        self.planning = !self.planning;
        self.copy_focus = false;
        Task::none()
    }

    fn handle_abort_gesture(&mut self) {
        if let Some(origin) = self.gesture.take() {
            self.grid.rollback(origin, &self.session.data.schedule);
        } else {
            self.grid.drag_preview(None);
        }
        self.finish_gesture();
    }

    fn handle_slot(&mut self, at: i64, context: bool) -> Task<Message> {
        self.grid.segment = None;
        self.grid.selected.clear();
        self.grid.slot = Some(at);
        self.last = None;
        if context {
            return self.open_editor(Panel::Slot, None);
        }
        Task::none()
    }

    pub(super) fn handle_timetable(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Hover(hot, corner) if self.editor.is_none() => {
                self.handle_hover(hot, corner);
            }
            Message::LinkHover(link) if self.editor.is_none() => {
                if link.is_some() {
                    self.grid.corner = None;
                }
                self.grid.hovered_link = link;
            }
            Message::CornerEdit(key, reaction)
                if self.editor.is_none() && key.0 < self.grid.blocks.len() =>
            {
                return self.handle_corner_edit(key, reaction);
            }
            Message::Shift(shift) => {
                self.shift = shift;
                if self.copy_focus || self.copy_hover {
                    self.preview_previous();
                }
            }
            Message::CopyHover(hover) => {
                self.copy_hover = hover && self.editor.is_none() && self.planning;
                self.preview_previous();
            }
            Message::QuickCopy if self.planning && self.editor.is_none() => {
                if !self.shift {
                    return self.open_editor(Panel::CopyWeek, None);
                }
                self.clear_copy_preview();
                return self.apply(Message::QuickCopy);
            }
            Message::Planning => return self.handle_planning_toggle(),
            Message::PreviewWeek(week) => self.preview_week(week),
            Message::View(view) => {
                self.grid.viewport = view;
                self.grid.hovered_link = None;
            }
            Message::Week(step) => self.handle_week_step(step),
            Message::Drop(crate::timetable::DropPlan::Create(a, b)) => {
                self.grid.selected.clear();
                self.grid.slot = None;
                return self.open_editor(Panel::Create, Some((a, b)));
            }
            Message::BeginGesture => {
                self.grid.cue = None;
                self.gesture = Some(self.grid.origin());
                self.copy_focus = false;
            }
            Message::Segment(day, action) => {
                self.grid.segment = Some(day);
                return self.update(*action);
            }
            Message::AbortGesture => self.handle_abort_gesture(),
            Message::EndRuler(view) => self.grid.viewport = view,
            Message::DragWeek(week) if self.editor.is_none() => {
                self.grid.week = week;
                self.grid.preview(vec![], false);
                self.grid.refresh(&self.session.data.schedule);
            }
            Message::Drag(plan) if self.editor.is_none() => {
                self.copy_focus = false;
                self.grid.hot = None;
                self.grid.hovered_link = None;
                self.grid.corner = None;
                self.grid.drag_preview(plan);
            }
            Message::Drop(plan) => {
                // Keep the release frame until the write finishes, even when
                // the final pointer event arrived in the same frame as release.
                self.grid.drag_preview(Some(plan.clone()));
                return self.apply(Message::Drop(plan));
            }
            Message::Group(ids) => {
                self.grid.segment = None;
                self.grid.slot = None;
                self.grid.selected = ids;
            }
            Message::Slot(at, context) => return self.handle_slot(at, context),
            Message::At(rect, action) => {
                let task = self.update(*action);
                if let Some(e) = self.editor.as_mut() {
                    e.anchor = Some(rect)
                }
                return task;
            }
            Message::LocateNow => {
                self.grid.now = now();
                self.grid.locate();
            }
            Message::CueFrame(at) => self.grid.cue = self.grid.cue.and_then(|c| c.advance(at)),
            _ => {}
        }
        Task::none()
    }
}
