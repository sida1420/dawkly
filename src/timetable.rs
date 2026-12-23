use super::Message;
mod corner;
mod layout;
pub use corner::Corner;
mod edges;
mod overlap;
mod paint;
#[cfg(test)]
mod tests;
mod viewport;
mod wiggle;

use dawkly_core::{
    calendar::{Transfer, DAY, WEEK},
    scale::DayScale,
    workspace::{Block, Schedule, Workspace},
};
use iced::keyboard;
use iced::widget::canvas::{self, Geometry};
use iced::{mouse, Point, Rectangle, Renderer, Size, Theme};
pub use viewport::Viewport;

use layout::Layout;

pub fn clock(m: i64) -> String {
    let t = m.rem_euclid(DAY);
    format!("{:02}:{:02}", t / 60, t % 60)
}

#[derive(Clone, Debug, PartialEq)]
pub struct HoveredLink {
    pub card: usize,
    pub url: url::Url,
    pub raw: String,
    pub area: Rectangle,
}

#[derive(Clone, Copy, PartialEq)]
pub enum ClickTarget {
    Card(usize, CardPart),
    Corner(Corner, bool),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CardPart {
    Activity,
    Time,
    Description,
}

#[derive(Clone, PartialEq)]
enum Preview {
    Normal,
    Break(String),
    Drag { selected: usize },
    Draft,
}
#[derive(Clone)]
pub struct Origin {
    week: i64,
    viewport: Viewport,
    selected: Vec<usize>,
    focus: Option<usize>,
    segment: Option<i64>,
    slot: Option<i64>,
}
pub struct Grid {
    pub segment: Option<i64>,
    pub slot: Option<i64>,
    pub focus: Option<usize>,
    layout: Layout,
    bounds: std::cell::Cell<Option<Rectangle>>,
    paint_cache: paint::Background,
    note_previews: corner::Previews,
    note_hits: std::cell::RefCell<Vec<(Corner, Rectangle)>>,
    pub hot: Option<Corner>,
    pub corner: Option<Corner>,
    pub hovered_link: Option<HoveredLink>,
    descriptions: bool,
    pub compact_links: bool,
    pub(super) scale: DayScale,
    pub viewport: Viewport,
    pub scale_week: i64,
    pub display_scale: f32,
    pub twelve: bool,
    pub times: bool,
    pub icons: bool,
    pub notes: bool,
    pub reactions: bool,
    pub dim_past: bool,
    pub wiggle: bool,
    pub cue: Option<wiggle::Cue>,
    pub blocks: Vec<Block>,
    pub ghosts: Vec<Block>,
    moving: bool,
    preview_kind: Preview,
    pub week: i64,
    pub selected: Vec<usize>,
    pub now: i64,
    pub generation: u64,
    pub snap: i64,
    activities: std::collections::HashMap<String, (String, Option<String>)>,
    pub color_preview: Option<(String, bool)>,
}
#[derive(Default)]
pub struct Pointer {
    event_position: Option<Point>,
    ctrl_press: bool,
    drag: Option<Drag>,
    ruler: Option<viewport::Stretch>,
    wiggle: wiggle::Wiggle,
    modifiers: keyboard::Modifiers,
    hovered_card: Option<Corner>,
}
#[derive(PartialEq, Clone, Copy, Debug)]
enum Mode {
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
    fn ranges(&self) -> Vec<(i64, i64)> {
        match self {
            Self::Create(a, b) | Self::Resize(_, a, b) => vec![(*a, *b)],
            Self::Transfer(_, blocks) => blocks.iter().map(|b| (b.start, b.end)).collect(),
        }
    }
}
struct Drag {
    edges: edges::Edges,
    intent: Option<Transfer>,
    vertical: std::cmp::Ordering,
    contact: Option<(i64, std::cmp::Ordering)>,
    week: i64,
    generation: u64,
    origin: Point,
    current: Point,
    mode: Mode,
    hit: Option<usize>,
}
impl Drag {
    // A neighbour returns toward its original time when we back off.
    // It cannot switch sides until contact breaks.
    fn push_direction(&self, source: &Block, at: i64, week: &[Block]) -> std::cmp::Ordering {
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
    fn started(&self) -> bool {
        self.intent.is_some()
            || self.edges.origin.is_some()
            || self.origin.distance(self.current) > 3.
    }
    fn area(&self) -> Rectangle {
        Rectangle {
            x: self.origin.x.min(self.current.x),
            y: self.origin.y.min(self.current.y),
            width: (self.origin.x - self.current.x).abs(),
            height: (self.origin.y - self.current.y).abs(),
        }
    }
}
impl Grid {
    pub fn new(schedule: &Schedule, week: i64, now: i64, snap: i64) -> Self {
        let mut grid = Self {
            layout: Layout::default(),
            bounds: Default::default(),
            paint_cache: Default::default(),
            note_previews: Default::default(),
            note_hits: Default::default(),
            slot: None,
            focus: None,
            hot: None,
            corner: None,
            hovered_link: None,
            segment: None,
            descriptions: false,
            compact_links: false,
            scale: DayScale::default(),
            viewport: Viewport::default(),
            scale_week: week,
            display_scale: 1.,
            twelve: false,
            times: true,
            icons: true,
            notes: false,
            reactions: true,
            dim_past: false,
            wiggle: false,
            cue: None,
            blocks: vec![],
            ghosts: vec![],
            moving: false,
            preview_kind: Preview::Normal,
            week,
            now,
            selected: vec![],
            activities: Default::default(),
            color_preview: None,

            generation: 0,
            snap,
        };
        grid.refresh(schedule);
        grid
    }
    pub fn origin(&self) -> Origin {
        Origin {
            week: self.week,
            viewport: self.viewport,
            selected: self.selected.clone(),
            focus: self.focus,
            segment: self.segment,
            slot: self.slot,
        }
    }
    pub fn rollback(&mut self, origin: Origin, schedule: &Schedule) {
        self.drag_preview(None);
        if self.week != origin.week {
            self.week = origin.week;
            self.refresh(schedule);
        }
        self.viewport = origin.viewport;
        self.selected = origin.selected;
        self.focus = origin.focus;
        self.segment = origin.segment;
        self.slot = origin.slot;
    }
    pub fn elapsed(&self, b: &Block) -> bool {
        self.dim_past && (self.week..self.week + WEEK).contains(&self.now) && b.end <= self.now
    }
    pub fn refresh(&mut self, schedule: &Schedule) {
        self.segment = None;
        self.generation += 1;
        self.cue = None;
        self.hot = None;
        self.hovered_link = None;
        self.slot = None;
        self.focus = None;
        self.corner = None;
        self.clear_render_data();
        self.selected.clear();
        self.activities.clear();
        self.include_activities(schedule);
        self.blocks = schedule.in_range(self.week, self.week + WEEK);
    }
    pub fn include_activities(&mut self, schedule: &Schedule) {
        self.activities.extend(
            schedule
                .activities
                .iter()
                .map(|a| (a.id.clone(), (a.name.clone(), a.profile.icon.clone()))),
        );
    }
    pub fn anchor(&self, start: i64) -> Option<Rectangle> {
        let b = self.bounds.get()?;
        let w = (b.width - self.gutter()) / 7.;
        let day = (start - self.week).div_euclid(DAY).clamp(0, 6);
        let x = b.x + self.gutter() + w * day as f32;
        let y = self
            .viewport
            .screen(self.scale.fraction_at(start.rem_euclid(DAY)));
        Some(Rectangle::new(
            Point::new(x, b.y + y.clamp(0., 1.) * b.height),
            Size::new(w, 0.),
        ))
    }
    pub fn configure(&mut self, data: &Workspace, current_week: i64) {
        let prefs = &data.preferences;
        let anchor = self.saved_view();
        self.scale_week = current_week;
        self.scale = DayScale::for_schedule(
            &data.schedule,
            current_week,
            prefs["activeRange"].as_f64().unwrap_or(1.),
        );
        self.restore_view(anchor);
        self.descriptions = prefs["descriptionDisplay"] == "block";
        self.compact_links = prefs["compactLinks"].as_bool().unwrap_or(false);
        self.hovered_link = None;
        self.wiggle = prefs["wiggle"].as_bool().unwrap_or(false);
        self.twelve = prefs["clock"] == "12";
        self.icons = prefs["blockIcons"].as_bool().unwrap_or(true);
        self.notes = prefs["blockNotes"].as_bool().unwrap_or(false);
        self.reactions = prefs["blockReactions"].as_bool().unwrap_or(true);
        self.dim_past = prefs["dimPastBlocks"].as_bool().unwrap_or(false);
        if !self.notes {
            self.corner = None;
        }
        self.times = prefs["blockTimes"].as_bool().unwrap_or(true);
        self.clear_render_data();
    }
    pub fn preview(&mut self, ghosts: Vec<Block>, moving: bool) {
        self.set_preview(ghosts, moving, Preview::Normal);
    }
    pub fn preview_break(&mut self, series: String, removed: Vec<Block>) {
        self.set_preview(removed, true, Preview::Break(series));
    }
    pub fn creation_preview(&mut self, block: Block) {
        self.set_preview(vec![block], false, Preview::Draft);
    }
    fn set_preview(&mut self, ghosts: Vec<Block>, moving: bool, kind: Preview) {
        if self.ghosts == ghosts && moving == self.moving && kind == self.preview_kind {
            return;
        }
        // Break also changes stationary repeat indicators when no blocks disappear.
        let local = |kind: &Preview, empty| match kind {
            Preview::Drag { .. } => true,
            Preview::Break(_) => false,
            _ => empty,
        };
        if local(&kind, ghosts.is_empty()) && local(&self.preview_kind, self.ghosts.is_empty()) {
            self.layout.invalidate_preview();
            self.note_hits.get_mut().clear();
            self.note_previews.clear_ghosts(self.blocks.len());
        } else {
            self.clear_render_data();
        }
        self.ghosts = ghosts;
        self.moving = moving;
        self.preview_kind = kind;
    }
    pub fn drag_preview(&mut self, plan: Option<DropPlan>) {
        self.hovered_link = None;
        match plan {
            Some(DropPlan::Resize(i, start, end)) => {
                let mut block = self.blocks[i].clone();
                block.start = start;
                block.end = end;
                self.set_preview(vec![block], true, Preview::Drag { selected: 1 })
            }
            Some(DropPlan::Transfer(op, blocks)) => {
                let selected = transfer_selection(op, blocks.len());
                self.set_preview(blocks, op != Transfer::Copy, Preview::Drag { selected })
            }
            _ => self.preview(Vec::new(), false),
        }
    }
    fn display_block(&self, index: usize) -> &Block {
        self.blocks
            .get(index)
            .unwrap_or_else(|| &self.ghosts[index - self.blocks.len()])
    }
    pub fn clear_render_data(&mut self) {
        self.paint_cache = Default::default();
        self.note_previews = Default::default();
        self.note_hits.get_mut().clear();
        self.layout = Layout::default();
    }
    pub fn saved_view(&self) -> (f32, i64) {
        self.viewport.saved(&self.scale)
    }
    pub fn restore_view(&mut self, view: (f32, i64)) {
        self.viewport = Viewport::restore(view, &self.scale);
    }
    fn surface(&self, size: Size) -> Size {
        Size::new(size.width, size.height * self.viewport.zoom())
    }
    pub fn gutter(&self) -> f32 {
        if self.twelve {
            74.
        } else {
            55.
        }
    }
    pub fn time(&self, m: i64) -> String {
        if !self.twelve {
            return if m == DAY { "24:00".into() } else { clock(m) };
        }
        let t = m.rem_euclid(DAY);
        format!(
            "{}:{:02} {}",
            (t / 60 + 11) % 12 + 1,
            t % 60,
            if t < 720 { "AM" } else { "PM" }
        )
    }
    fn interval(&self, b: &Block, start: i64) -> String {
        format!(
            "{} - {}",
            self.time((b.start - start).max(0)),
            self.time((b.end - start).min(DAY))
        )
    }
    pub fn first_selected(&self) -> Option<&Block> {
        self.selected.first().and_then(|&i| self.blocks.get(i))
    }
    pub fn color_for<'a>(&'a self, b: &'a Block) -> &'a str {
        if let Some((color, across)) = &self.color_preview {
            if let Some(source) = self.first_selected() {
                if b.id == source.id
                    || (*across && !source.standalone() && b.activity_id == source.activity_id)
                {
                    return color;
                }
            }
        }
        &b.color
    }
    pub fn name<'a>(&'a self, b: &'a Block) -> &'a str {
        if let Some(title) = &b.profile.title {
            return title;
        }
        self.activities
            .get(&b.activity_id)
            .map(|(name, _)| name.as_str())
            .unwrap_or("")
    }
    fn targets(&self, i: usize) -> Vec<usize> {
        if self.selected.contains(&i) {
            self.selected.clone()
        } else {
            vec![i]
        }
    }
    fn marquee(&self, d: &Drag, size: Size) -> Vec<usize> {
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
    fn hit(&self, b: Rectangle, p: Point) -> Option<(usize, Rectangle, i64)> {
        self.layout
            .get(self, b.size())
            .iter()
            .rev()
            .find_map(|&(i, r, day)| {
                let rect = self.viewport.visible(r, b.height)?;
                (i < self.blocks.len() && rect.contains(p)).then_some((i, rect, day))
            })
    }
    fn note_at(&self, p: Point) -> Option<Corner> {
        self.note_hits
            .borrow()
            .iter()
            .rev()
            .find(|(_, rect)| rect.contains(p))
            .map(|(key, _)| *key)
    }
    fn surface_hot(&self, hot: Option<Corner>) -> Option<Corner> {
        hot.filter(|&Corner(i, _)| {
            self.blocks.get(i).is_some_and(|b| {
                (self.notes && self.note(b).is_empty()) || self.next_today(b.start)
            })
        })
    }
    fn note<'a>(&self, b: &'a Block) -> &'a str {
        if self.notes {
            b.profile.note.as_deref().unwrap_or("")
        } else {
            ""
        }
    }
    fn reaction<'a>(&self, b: &'a Block) -> Option<&'a str> {
        b.profile
            .reaction
            .as_deref()
            .filter(|s| self.reactions && !s.is_empty())
    }
    fn icon<'a>(&'a self, b: &'a Block) -> Option<&'a str> {
        if !self.icons {
            return None;
        }
        b.profile
            .icon
            .as_ref()
            .or_else(|| {
                self.activities
                    .get(&b.activity_id)
                    .and_then(|(_, icon)| icon.as_ref())
            })
            .filter(|s| !s.is_empty())
            .map(String::as_str)
    }
    // Share the same title budget between the canvas and the corner overlay.
    fn heading<'a>(&'a self, b: &'a Block, width: f32) -> (Option<&'a str>, bool, f32) {
        use unicode_segmentation::UnicodeSegmentation;
        let title = self.name(b).graphemes(true).count() as f32 * 7.;
        let mut spare = width - 17. - title;
        let reserve = if !self.note(b).is_empty() { 18. } else { 0. };
        let icon = self.icon(b).filter(|_| spare >= reserve + 18.);
        if icon.is_some() {
            spare -= 18.
        }
        let repeat = spare >= reserve + 14.
            && b.profile.series_id.as_ref().is_some_and(
                |id| !matches!(&self.preview_kind, Preview::Break(series) if series == id),
            );
        if repeat {
            spare -= 14.
        }
        (icon, repeat, spare.max(18.))
    }
    fn time_row(&self, height: f32) -> Option<f32> {
        (self.times && height >= 26.).then(|| 18. + layout::offsets(height as f64, true).1 as f32)
    }
    pub(super) fn icon_rect(&self, r: Rectangle) -> Option<Rectangle> {
        if r.height < 12. {
            return None;
        }
        let y = 6. + layout::offsets(r.height as f64, self.times).0 as f32;
        Some(Rectangle::new(
            Point::new(r.x + 7., r.y + y),
            Size::new(15., 14.),
        ))
    }
    fn description_end(&self, b: &Block, height: f32) -> f32 {
        height - if self.reaction(b).is_some() { 18. } else { 2. }
    }
    fn description_row(&self, b: &Block, height: f32) -> Option<f32> {
        if !self.descriptions || b.profile.description.as_deref()?.trim().is_empty() {
            return None;
        }
        let y = if self.times { 32. } else { 18. };
        (self.description_end(b, height) >= y + 13.).then_some(y)
    }
    fn card_part(&self, b: &Block, height: f32, y: f32) -> CardPart {
        if self
            .description_row(b, height)
            .is_some_and(|top| (top..self.description_end(b, height)).contains(&y))
        {
            CardPart::Description
        } else if self
            .time_row(height)
            .is_some_and(|top| (top..top + 13.).contains(&y))
        {
            CardPart::Time
        } else {
            CardPart::Activity
        }
    }
    fn grip(&self, i: usize, r: Rectangle, base: i64, p: Point) -> Mode {
        let card = &self.blocks[i];
        if self.selected.len() > 1 && self.selected.contains(&i) || r.height < 18. {
            return Mode::Move;
        }
        let grip = 6.;
        if p.y - r.y < grip && card.start >= base {
            Mode::Start
        } else if r.y + r.height - p.y < grip && card.end <= base + DAY {
            Mode::End
        } else {
            Mode::Move
        }
    }
    fn next_today(&self, start: i64) -> bool {
        start > self.now
            && start.div_euclid(DAY) == self.now.div_euclid(DAY)
            && !self
                .blocks
                .iter()
                .any(|b| self.now < b.start && b.start < start)
    }
    fn point_time(&self, p: Point, size: Size) -> (i64, f64) {
        let day = (((p.x - self.gutter()) * 7. / (size.width - self.gutter())) as i64).clamp(0, 6);
        let minute = self
            .scale
            .minute_at(self.viewport.day((p.y / size.height).clamp(0., 1.)));
        (self.week + day * DAY, minute)
    }
    fn snap_minute(&self, m: f64) -> i64 {
        (m / self.snap as f64 + 0.5).floor() as i64 * self.snap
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
    fn live_plan(&self, d: &mut Drag, size: Size, mods: keyboard::Modifiers) -> Option<DropPlan> {
        let mut contact = None;
        let plan = self.plan(d, size, mods, true, &mut contact);
        d.contact = contact;
        plan
    }
    fn proposal(&self, d: &Drag, size: Size, mods: keyboard::Modifiers) -> Option<DropPlan> {
        self.plan(d, size, mods, true, &mut None)
    }
    fn plan(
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
        let publish = |msg| Some(Action::publish(msg).and_capture());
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
                return Some(Action::request_redraw());
            }
            Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                state.modifiers = *m;
                if let Some(d) = &mut state.drag {
                    if d.mode == Mode::Move && d.started() {
                        d.intent = Some(Transfer::from_modifiers(m.control(), m.alt()));
                    }
                    if d.hit.is_some()
                        && matches!(d.mode, Mode::Start | Mode::End | Mode::Move)
                        && d.generation == self.generation
                        && d.week == self.week
                        && d.started()
                    {
                        return publish(Message::Drag(self.live_plan(
                            d,
                            b.size(),
                            state.modifiers,
                        )));
                    }
                    return Some(Action::request_redraw());
                }
            }
            Event::Window(iced::window::Event::Unfocused)
            | Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            }) => {
                let dragging = state.drag.take().is_some();
                state.modifiers = Default::default();
                if let Some(ruler) = state.ruler.take() {
                    return publish(Message::EndRuler(ruler.initial));
                }
                if dragging {
                    return publish(Message::AbortGesture);
                }
                return Some(Action::request_redraw());
            }
            Event::Mouse(Mouse::WheelScrolled { delta })
                if state.drag.is_none() && state.ruler.is_none() =>
            {
                let p = cursor.position_in(b)?;
                let view = self.viewport.wheel(
                    *delta,
                    p.y / b.height,
                    b.height,
                    state.modifiers.control(),
                );
                if view != self.viewport {
                    return publish(Message::View(view));
                }
                if self.hovered_link.is_some() {
                    return publish(Message::LinkHover(None));
                }
            }
            Event::Mouse(Mouse::ButtonPressed(button @ (Button::Left | Button::Right))) => {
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
                    if *button == Button::Left {
                        state.ruler = Some(viewport::Stretch {
                            origin: p,
                            initial: self.viewport,
                        });
                        return publish(Message::BeginGesture);
                    }
                    return None;
                }
                if *button == Button::Left {
                    if let Some(key) = self.note_at(p).filter(|key| key.0 < self.blocks.len()) {
                        return publish(Message::CornerEdit(key, false));
                    }
                }
                state.wiggle.reset();
                let target = self.hit(b, p);
                let mode = if *button == Button::Right {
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
                return publish(Message::BeginGesture);
            }
            Event::Window(iced::window::Event::RedrawRequested(now)) if state.drag.is_some() => {
                return self.watch_edges(state.drag.as_mut()?, b.size(), *now, state.modifiers);
            }
            Event::Mouse(Mouse::CursorMoved { position }) => {
                if let Some(ruler) = &state.ruler {
                    let view = ruler.preview(position.y - b.y, b.height);
                    return if view != self.viewport {
                        publish(Message::View(view))
                    } else {
                        Some(Action::capture())
                    };
                }
                if state.drag.is_none() {
                    if self.wiggle
                        && (self.week..self.week + WEEK).contains(&self.now)
                        && b.contains(*position)
                        && cursor.position_in(b).is_some()
                        && state.wiggle.sample(*position, std::time::Instant::now())
                    {
                        return publish(Message::LocateNow);
                    }
                    // Stack masks the canvas cursor under interactive children.
                    // Use the actual movement once for both card and note hover.
                    let point = mouse::Cursor::Available(*position).position_in(b);
                    let corner = point.and_then(|p| self.note_at(p));
                    let hot = corner.or_else(|| {
                        point
                            .and_then(|p| self.hit(b, p))
                            .map(|(i, _, day)| Corner(i, day))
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
                    return (hot.is_none() || card_changed).then(Action::request_redraw);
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
                        return Some(Action::capture());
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
                return Some(Action::request_redraw().and_capture());
            }
            Event::Mouse(Mouse::ButtonReleased(button)) => {
                if *button == Button::Left {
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
                    Button::Right
                } else {
                    Button::Left
                };
                if *button != expected {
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
                    let context = *button == Button::Right;
                    let anchor = Rectangle::new(
                        Point::new(b.x + d.current.x, b.y + d.current.y),
                        Size::ZERO,
                    );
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
                return publish(Message::AbortGesture);
            }
            _ => {}
        }
        None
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
