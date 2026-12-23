use super::Message;
mod corner;
pub use corner::Corner;
mod edges;
mod gesture;
pub(crate) use gesture::transfer_selection;
pub use gesture::DropPlan;
use gesture::{Drag, Mode, Preview};
mod layout;
mod overlap;
mod paint;
#[cfg(test)]
mod tests;
mod viewport;
pub use viewport::Viewport;
mod wiggle;

use dawkly_core::{
    calendar::{Transfer, DAY, WEEK},
    scale::DayScale,
    workspace::{Block, Schedule, Workspace},
};
use iced::keyboard;
use iced::widget::canvas;
#[cfg(test)]
use iced::{mouse, Renderer};
use iced::{Point, Rectangle, Size};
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
}
