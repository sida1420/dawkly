use super::Message;
use super::{edges, Grid, Pointer};
use dawkly_core::{
    calendar::{Transfer, DAY, WEEK},
    workspace::Block,
};
use iced::keyboard;
use iced::widget::canvas::{self, Geometry};
use iced::{mouse, Point, Rectangle, Renderer, Size, Theme};

#[derive(Clone, PartialEq)]
pub(super) enum Preview {
    Normal,
    Break(String),
    Drag { selected: usize },
    Draft,
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub(super) enum Mode {
    Create,
    Select,
    Move,
    Start,
    End,
}

#[derive(Clone)]
pub enum DropPlan {
    Create(i64, i64),
    Resize(usize, i64, i64),
    Transfer(Transfer, Vec<Block>),
}

// Push includes displaced neighbours after the block being dragged.
pub(crate) fn transfer_selection(op: Transfer, count: usize) -> usize {
    if op == Transfer::Push {
        count.min(1)
    } else {
        count
    }
}

impl DropPlan {
    #[cfg(test)]
    pub(super) fn ranges(&self) -> Vec<(i64, i64)> {
        match self {
            Self::Create(a, b) | Self::Resize(_, a, b) => vec![(*a, *b)],
            Self::Transfer(_, blocks) => blocks.iter().map(|b| (b.start, b.end)).collect(),
        }
    }
}

pub(super) struct Drag {
    pub(super) edges: edges::Edges,
    pub(super) intent: Option<Transfer>,
    pub(super) vertical: std::cmp::Ordering,
    pub(super) contact: Option<(i64, std::cmp::Ordering)>,
    pub(super) week: i64,
    pub(super) generation: u64,
    pub(super) origin: Point,
    pub(super) current: Point,
    pub(super) mode: Mode,
    pub(super) hit: Option<usize>,
}

impl Drag {
    // A neighbour returns toward its original time when we back off.
    // It cannot switch sides until contact breaks.
    pub(super) fn push_direction(
        &self,
        source: &Block,
        at: i64,
        week: &[Block],
    ) -> std::cmp::Ordering {
        use std::cmp::Ordering;
        let day = at.div_euclid(DAY) * DAY;
        let length = source.end - source.start;
        if let Some((last, direction)) = self.contact {
            if week.iter().any(|b| {
                b.id != source.id
                    && b.start >= day
                    && b.end <= day + DAY
                    && b.start < last.min(at) + length
                    && last.max(at) < b.end
            }) {
                return direction;
            }
        }
        match self.vertical {
            Ordering::Equal if at - day < source.start.rem_euclid(DAY) => Ordering::Less,
            Ordering::Equal => Ordering::Greater,
            travel => travel,
        }
    }

    pub(super) fn started(&self) -> bool {
        self.intent.is_some()
            || self.edges.origin.is_some()
            || self.origin.distance(self.current) > 3.
    }

    pub(super) fn area(&self) -> Rectangle {
        Rectangle {
            x: self.origin.x.min(self.current.x),
            y: self.origin.y.min(self.current.y),
            width: (self.origin.x - self.current.x).abs(),
            height: (self.origin.y - self.current.y).abs(),
        }
    }
}

fn publish(msg: Message) -> Option<canvas::Action<Message>> {
    Some(canvas::Action::publish(msg).and_capture())
}

impl Grid {
    pub(super) fn marquee(&self, d: &Drag, size: Size) -> Vec<usize> {
        let mut area = d.area();
        area.y += self.viewport.offset(size.height);
        let mut ids = Vec::new();
        for (i, r, _) in self.layout.get(self, size).iter().copied() {
            if i < self.blocks.len() && area.intersects(&r) && !ids.contains(&i) {
                ids.push(i)
            }
        }
        ids
    }

    // Shift changes precision without changing the scale of the gesture.
    fn drag_minutes(&self, minutes: f64, mods: keyboard::Modifiers) -> i64 {
        if mods.shift() {
            minutes.round() as i64
        } else {
            self.snap_minute(minutes)
        }
    }

    fn drag_sources<'a>(&'a self, d: &'a Drag, i: usize, op: Transfer) -> Vec<&'a Block> {
        if !d.edges.sources.is_empty() {
            return d
                .edges
                .sources
                .iter()
                .filter(|(index, _)| op != Transfer::Push || *index == i)
                .map(|(_, block)| block)
                .collect();
        }
        if op == Transfer::Push {
            return vec![&self.blocks[i]];
        }
        self.targets(i)
            .into_iter()
            .map(|i| &self.blocks[i])
            .collect()
    }

    pub(super) fn live_plan(
        &self,
        d: &mut Drag,
        size: Size,
        mods: keyboard::Modifiers,
    ) -> Option<DropPlan> {
        let mut contact = None;
        let plan = self.plan(d, size, mods, true, &mut contact);
        d.contact = contact;
        plan
    }

    pub(super) fn proposal(
        &self,
        d: &Drag,
        size: Size,
        mods: keyboard::Modifiers,
    ) -> Option<DropPlan> {
        self.plan(d, size, mods, true, &mut None)
    }

    pub(super) fn plan(
        &self,
        d: &Drag,
        size: Size,
        mods: keyboard::Modifiers,
        preview: bool,
        contact: &mut Option<(i64, std::cmp::Ordering)>,
    ) -> Option<DropPlan> {
        let (start, origin) = d
            .edges
            .origin
            .unwrap_or_else(|| self.point_time(d.origin, size));
        let (end, current) = self.point_time(d.current, size);
        let Some(i) = d.hit else {
            let a = start + self.snap_minute(origin);
            let b = end + self.drag_minutes(current, mods);
            return (a != b).then_some(DropPlan::Create(a.min(b), a.max(b)));
        };
        let delta = self.drag_minutes(current - origin, mods);
        match d.mode {
            Mode::Start => Some(DropPlan::Resize(
                i,
                (self.blocks[i].start + delta)
                    .clamp(start, start + DAY)
                    .min(self.blocks[i].end - self.snap),
                self.blocks[i].end,
            )),
            Mode::End => Some(DropPlan::Resize(
                i,
                self.blocks[i].start,
                (self.blocks[i].end + delta)
                    .clamp(start, start + DAY)
                    .max(self.blocks[i].start + self.snap),
            )),
            _ => {
                let op = d
                    .intent
                    .unwrap_or_else(|| Transfer::from_modifiers(mods.control(), mods.alt()));
                let sources = self.drag_sources(d, i, op);
                let source = *sources.first()?;
                let mut shift = delta + end - start;
                let mut direction = d.vertical;
                if op == Transfer::Push {
                    // Keep the grabbed card on the pointer day even at midnight.
                    let length = source.end - source.start;
                    if length > DAY {
                        return None;
                    }
                    let at = end + (source.start.rem_euclid(DAY) + delta).clamp(0, DAY - length);
                    shift = at - source.start;
                    if shift != 0 {
                        direction = d.push_direction(source, at, &self.blocks);
                        *contact = Some((at, direction));
                    }
                } else if sources.len() > 1 {
                    let low = sources.iter().map(|b| b.start).min().unwrap();
                    let high = sources.iter().map(|b| b.end).max().unwrap();
                    // Clamp relative offsets within the destination week.
                    let turn = -(start - self.week).div_euclid(WEEK) * WEEK;
                    let unit = if mods.shift() { 1 } else { self.snap };
                    shift = shift.clamp(
                        turn - ((low + turn - self.week).max(0) / unit) * unit,
                        turn + ((self.week + WEEK - high - turn).max(0) / unit) * unit,
                    );
                }

                // A snapped return to the source is still a live gesture, but
                // releasing it must not write, duplicate or push anything.
                if preview && shift == 0 {
                    return Some(DropPlan::Transfer(
                        Transfer::Move,
                        sources.into_iter().cloned().collect(),
                    ));
                }
                op.plan_drag(&sources, source.start + shift, &self.blocks, direction)
                    .map(|blocks| DropPlan::Transfer(op, blocks))
            }
        }
    }

    fn on_modifiers_changed(
        &self,
        state: &mut Pointer,
        mods: keyboard::Modifiers,
        b: Rectangle,
    ) -> Option<canvas::Action<Message>> {
        state.modifiers = mods;
        let d = state.drag.as_mut()?;
        if d.mode == Mode::Move && d.started() {
            d.intent = Some(Transfer::from_modifiers(mods.control(), mods.alt()));
        }
        if d.hit.is_some()
            && matches!(d.mode, Mode::Start | Mode::End | Mode::Move)
            && d.generation == self.generation
            && d.week == self.week
            && d.started()
        {
            return publish(Message::Drag(self.live_plan(d, b.size(), state.modifiers)));
        }
        Some(canvas::Action::request_redraw())
    }

    fn on_cancel_gesture(&self, state: &mut Pointer) -> Option<canvas::Action<Message>> {
        let dragging = state.drag.take().is_some();
        state.modifiers = Default::default();
        if let Some(ruler) = state.ruler.take() {
            return publish(Message::EndRuler(ruler.initial));
        }
        if dragging {
            return publish(Message::AbortGesture);
        }
        Some(canvas::Action::request_redraw())
    }

    fn on_wheel_scrolled(
        &self,
        state: &Pointer,
        delta: mouse::ScrollDelta,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let p = cursor.position_in(b)?;
        let view = self
            .viewport
            .wheel(delta, p.y / b.height, b.height, state.modifiers.control());
        if view != self.viewport {
            return publish(Message::View(view));
        }
        if self.hovered_link.is_some() {
            return publish(Message::LinkHover(None));
        }
        None
    }

    fn on_button_pressed(
        &self,
        state: &mut Pointer,
        button: mouse::Button,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        let p = state
            .event_position
            .take()
            .map(mouse::Cursor::Available)
            .unwrap_or(cursor)
            .position_in(b)?;
        if state.drag.is_some() || state.ruler.is_some() {
            return None;
        }
        if p.x < self.gutter() {
            if button == mouse::Button::Left {
                state.ruler = Some(super::viewport::Stretch {
                    origin: p,
                    initial: self.viewport,
                });
                return publish(Message::BeginGesture);
            }
            return None;
        }
        if button == mouse::Button::Left {
            if let Some(key) = self.note_at(p).filter(|key| key.0 < self.blocks.len()) {
                return publish(Message::CornerEdit(key, false));
            }
        }
        state.wiggle.reset();
        let target = self.hit(b, p);
        let mode = if button == mouse::Button::Right {
            Mode::Select
        } else if let Some((i, r, base)) = target {
            self.grip(i, r, base, p)
        } else {
            Mode::Create
        };
        state.ctrl_press = state.modifiers.control();
        state.drag = Some(Drag {
            edges: Default::default(),
            intent: None,
            vertical: std::cmp::Ordering::Equal,
            contact: None,
            week: self.week,
            generation: self.generation,
            origin: p,
            current: p,
            mode,
            hit: target.map(|(i, _, _)| i),
        });
        publish(Message::BeginGesture)
    }

    fn on_cursor_moved(
        &self,
        state: &mut Pointer,
        position: Point,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if let Some(ruler) = &state.ruler {
            let view = ruler.preview(position.y - b.y, b.height);
            return if view != self.viewport {
                publish(Message::View(view))
            } else {
                Some(canvas::Action::capture())
            };
        }
        if state.drag.is_none() {
            if self.wiggle
                && (self.week..self.week + WEEK).contains(&self.now)
                && b.contains(position)
                && cursor.position_in(b).is_some()
                && state.wiggle.sample(position, std::time::Instant::now())
            {
                return publish(Message::LocateNow);
            }
            // Stack masks the canvas cursor under interactive children.
            // Use the actual movement once for both card and note hover.
            let point = mouse::Cursor::Available(position).position_in(b);
            let corner = point.and_then(|p| self.note_at(p));
            let hot = corner.or_else(|| {
                point
                    .and_then(|p| self.hit(b, p))
                    .map(|(i, _, day)| super::Corner(i, day))
            });
            let surface_hot = self.surface_hot(hot);
            let link_hover = if self.compact_links && corner.is_none() {
                point.and_then(|p| {
                    self.hit(b, p)
                        .and_then(|(i, _, _)| self.paint_cache.link_hit_at(i, p))
                })
            } else {
                None
            };
            if link_hover.is_some() && link_hover != self.hovered_link {
                state.hovered_card = hot;
                return publish(Message::LinkHover(link_hover));
            }
            if (self.hot, self.corner) != (surface_hot, corner) {
                state.hovered_card = hot;
                return publish(Message::Hover(surface_hot, corner));
            }
            if link_hover != self.hovered_link {
                state.hovered_card = hot;
                return publish(Message::LinkHover(link_hover));
            }
            let card_changed = state.hovered_card != hot;
            state.hovered_card = hot;
            // Handles stay fixed while moving within the same card.
            return (hot.is_none() || card_changed).then(canvas::Action::request_redraw);
        }
        let d = state.drag.as_mut()?;
        let next = Point::new(position.x - b.x, position.y - b.y);
        let previous = std::mem::replace(&mut d.current, next);
        if d.mode != Mode::Select && d.started() {
            let (_, origin) = d
                .edges
                .origin
                .unwrap_or_else(|| self.point_time(d.origin, b.size()));
            let slot = |p| {
                let (day, minute) = self.point_time(p, b.size());
                let reference = if d.hit.is_some() { origin } else { 0. };
                (day, self.drag_minutes(minute - reference, state.modifiers))
            };
            let old = slot(previous);
            let new = slot(next);
            if old.1 != new.1 {
                d.vertical = new.1.cmp(&old.1);
            }
            // A pointer can report hundreds of positions in one snapped
            // slot. Keep the last coordinates for release and edge timers.
            if old == new
                && d.origin.distance(previous) > 3.
                && !edges::at_edge(previous, b.size(), self.gutter())
                && !edges::at_edge(next, b.size(), self.gutter())
            {
                return Some(canvas::Action::capture());
            }
        }
        if d.mode == Mode::Move && d.origin.distance(d.current) > 3. {
            d.intent = Some(Transfer::from_modifiers(
                state.modifiers.control(),
                state.modifiers.alt(),
            ));
        }
        if d.hit.is_some()
            && d.mode != Mode::Select
            && d.generation == self.generation
            && d.week == self.week
        {
            let plan = if d.started() {
                self.live_plan(d, b.size(), state.modifiers)
            } else {
                None
            };
            return publish(Message::Drag(plan));
        }
        Some(canvas::Action::request_redraw().and_capture())
    }

    fn on_button_released(
        &self,
        state: &mut Pointer,
        button: mouse::Button,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if button == mouse::Button::Left {
            if let Some(ruler) = state.ruler.take() {
                if cursor
                    .position_in(b)
                    .is_some_and(|p| p.distance(ruler.origin) <= 3.)
                {
                    return publish(Message::EndRuler(ruler.initial));
                }
                return publish(Message::EndRuler(self.viewport));
            }
        }
        let expected = if state.drag.as_ref()?.mode == Mode::Select {
            mouse::Button::Right
        } else {
            mouse::Button::Left
        };
        if button != expected {
            return None;
        }
        let mut d = state.drag.take()?;
        if d.generation != self.generation || d.week != self.week {
            return publish(Message::AbortGesture);
        }
        if d.mode != Mode::Select
            && d.started()
            && (!Rectangle::new(Point::ORIGIN, b.size()).contains(d.current)
                || d.current.x < self.gutter()
                || matches!(cursor, mouse::Cursor::Unavailable))
        {
            return publish(Message::AbortGesture);
        }
        if !d.started() {
            let context = button == mouse::Button::Right;
            let anchor =
                Rectangle::new(Point::new(b.x + d.current.x, b.y + d.current.y), Size::ZERO);
            if let Some(i) = d.hit {
                let Some((_, r, day)) = self.hit(b, d.origin) else {
                    return publish(Message::AbortGesture);
                };
                if !context && d.mode == Mode::Move {
                    if state.ctrl_press && state.modifiers.control() {
                        if self.hit(b, d.current).is_none_or(|(j, _, _)| j != i) {
                            return publish(Message::AbortGesture);
                        }
                        if let Some(url) = crate::platform::links::first(&self.blocks[i]) {
                            return publish(Message::Link(url));
                        }
                    }
                    if let Some(hit) = self.paint_cache.link_hit_at(i, d.origin) {
                        return publish(Message::Link(hit.url));
                    }
                }
                let (anchor, action) = if context {
                    (
                        Rectangle::new(Point::new(b.x + r.x, b.y + r.y), r.size()),
                        Message::Context(i),
                    )
                } else {
                    (
                        anchor,
                        Message::Select(
                            i,
                            self.card_part(&self.blocks[i], r.height, d.origin.y - r.y),
                        ),
                    )
                };
                return publish(Message::At(
                    anchor,
                    Box::new(Message::Segment(day, Box::new(action))),
                ));
            }
            let (base, minute) = self.point_time(d.origin, b.size());
            let time = base + self.snap_minute(minute).clamp(0, DAY - self.snap);
            let slot = Message::Slot(time, context);
            return publish(if context {
                Message::At(self.anchor(time).unwrap_or(anchor), Box::new(slot))
            } else {
                slot
            });
        }
        if d.mode == Mode::Select {
            let ids = self.marquee(&d, b.size());
            return publish(Message::Group(ids));
        }
        if d.mode == Mode::Move {
            d.intent = Some(Transfer::from_modifiers(
                state.modifiers.control(),
                state.modifiers.alt(),
            ));
        }
        if let Some(plan) = self.plan(&d, b.size(), state.modifiers, false, &mut None) {
            return publish(Message::Drop(plan));
        }
        publish(Message::AbortGesture)
    }
}

impl canvas::Program<Message> for Grid {
    type State = Pointer;
    fn update(
        &self,
        state: &mut Pointer,
        event: &canvas::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        use canvas::{Action, Event};
        use mouse::{Button, Event as Mouse};
        // Iced passes one final cursor snapshot to every event in a batch.
        // Use the ordered move preceding a press, then discard it at redraw.
        match event {
            Event::Mouse(Mouse::CursorMoved { position }) => {
                if !b.contains(*position) || cursor.position_in(b).is_none() {
                    state.wiggle.reset();
                }
                state.event_position = Some(*position);
            }
            Event::Mouse(Mouse::CursorLeft) => {
                state.wiggle.reset();
                state.event_position = None;
            }
            Event::Window(_) => state.event_position = None,
            _ => {}
        }
        match event {
            Event::Mouse(Mouse::CursorLeft)
                if self.hot.is_some()
                    || self.corner.is_some()
                    || self.hovered_link.is_some()
                    || state.hovered_card.take().is_some() =>
            {
                if self.hot.is_some() || self.corner.is_some() {
                    return Some(Action::publish(Message::Hover(None, None)));
                }
                if self.hovered_link.is_some() {
                    return Some(Action::publish(Message::LinkHover(None)));
                }
                Some(Action::request_redraw())
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                self.on_modifiers_changed(state, *m, b)
            }
            Event::Window(iced::window::Event::Unfocused)
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => self.on_cancel_gesture(state),
            Event::Mouse(Mouse::WheelScrolled { delta })
                if state.drag.is_none() && state.ruler.is_none() =>
            {
                self.on_wheel_scrolled(state, *delta, b, cursor)
            }
            Event::Mouse(Mouse::ButtonPressed(button @ (Button::Left | Button::Right))) => {
                self.on_button_pressed(state, *button, b, cursor)
            }
            Event::Window(iced::window::Event::RedrawRequested(now)) if state.drag.is_some() => {
                self.watch_edges(state.drag.as_mut()?, b.size(), *now, state.modifiers)
            }
            Event::Mouse(Mouse::CursorMoved { position }) => {
                self.on_cursor_moved(state, *position, b, cursor)
            }
            Event::Mouse(Mouse::ButtonReleased(button)) => {
                self.on_button_released(state, *button, b, cursor)
            }
            _ => None,
        }
    }

    fn mouse_interaction(
        &self,
        state: &Pointer,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> mouse::Interaction {
        use mouse::Interaction as I;
        let Some(p) = cursor.position_in(b) else {
            return I::None;
        };
        if state.ruler.is_some() || p.x < self.gutter() {
            return I::ResizingVertically;
        }
        if state.drag.is_none() && self.note_at(p).is_some() {
            return I::Pointer;
        }
        let mode = state
            .drag
            .as_ref()
            .map(|d| d.mode)
            .or_else(|| self.hit(b, p).map(|(i, r, base)| self.grip(i, r, base, p)));
        match mode {
            Some(Mode::Start | Mode::End) => I::ResizingVertically,
            Some(Mode::Move) if state.drag.is_some() => I::Grabbing,
            Some(Mode::Move) => I::Pointer,
            _ => I::Crosshair,
        }
    }

    fn draw(
        &self,
        state: &Pointer,
        renderer: &Renderer,
        theme: &Theme,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        self.paint(
            state,
            renderer,
            b,
            theme.extended_palette().is_dark,
            cursor.position_in(b),
        )
        .split(&self.paint_cache)
    }
}
