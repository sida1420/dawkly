use super::super::corner;
use super::{label, stroke_bounds, Background, PaintCtx};
use crate::timetable::{Grid, DAY, WEEK};
use iced::widget::canvas::{self, Frame, Geometry, Path, Text};
use iced::{font, Color, Font, Pixels, Point, Rectangle, Renderer, Size};

#[derive(Clone, Copy, PartialEq)]
pub(super) struct DraftKey {
    pub(super) from: i64,
    pub(super) until: i64,
    pub(super) twelve: bool,
    pub(super) dark: bool,
    pub(super) guide: Option<i64>,
}

#[derive(Default)]
pub(super) struct DayLayer {
    pub(super) draft: canvas::Cache,
    pub(super) draft_key: std::cell::Cell<Option<DraftKey>>,
    pub(super) cards: std::cell::RefCell<Vec<CardKey>>,
    pub(super) links: std::cell::RefCell<Vec<crate::timetable::HoveredLink>>,
    pub(super) geometry: canvas::Cache,
}

impl DayLayer {
    fn clear_draft(&self) {
        self.draft.clear();
        self.draft_key.set(None);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct CardKey {
    pub(super) index: usize,
    pub(super) rect: Rectangle,
    pub(super) coverage: Coverage,
    pub(super) elapsed: bool,
    pub(super) focus: bool,
    pub(super) selected: Option<usize>,
    pub(super) hide_note: bool,
    pub(super) note_rect: Option<Rectangle>,
}

#[derive(PartialEq)]
pub(super) struct StyleKey {
    scale: f32,
    origin: Point,
    viewport: crate::timetable::Viewport,
    dark: bool,
}

#[derive(PartialEq)]
pub(super) struct StationaryKey {
    week: i64,
    generation: u64,
    now: i64,
    focus: Option<usize>,
    segment: Option<i64>,
    selected: Vec<usize>,
    corner: Option<crate::timetable::Corner>,
    times: bool,
    twelve: bool,
    descriptions: bool,
    compact_links: bool,
    icons: bool,
    notes: bool,
    reactions: bool,
    dim_past: bool,
    size: Size,
    dark: bool,
}

impl StationaryKey {
    fn capture(
        grid: &Grid,
        focus: Option<usize>,
        selection: &[usize],
        size: Size,
        dark: bool,
    ) -> Self {
        Self {
            week: grid.week,
            generation: grid.generation,
            now: grid.now,
            focus,
            segment: grid.segment,
            selected: selection.to_vec(),
            corner: grid.corner,
            times: grid.times,
            twelve: grid.twelve,
            descriptions: grid.descriptions,
            compact_links: grid.compact_links,
            icons: grid.icons,
            notes: grid.notes,
            reactions: grid.reactions,
            dim_past: grid.dim_past,
            size,
            dark,
        }
    }

    fn matches(
        &self,
        grid: &Grid,
        focus: Option<usize>,
        selection: &[usize],
        size: Size,
        dark: bool,
    ) -> bool {
        self.week == grid.week
            && self.generation == grid.generation
            && self.now == grid.now
            && self.focus == focus
            && self.segment == grid.segment
            && self.selected.as_slice() == selection
            && self.corner == grid.corner
            && self.times == grid.times
            && self.twelve == grid.twelve
            && self.descriptions == grid.descriptions
            && self.compact_links == grid.compact_links
            && self.icons == grid.icons
            && self.notes == grid.notes
            && self.reactions == grid.reactions
            && self.dim_past == grid.dim_past
            && self.size == size
            && self.dark == dark
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Coverage {
    pub(super) icon_covered: bool,
    pub(super) overlapping: bool,
}

impl Background {
    pub(in crate::timetable) fn link_hit_at(
        &self,
        card: usize,
        at: Point,
    ) -> Option<crate::timetable::HoveredLink> {
        self.days.iter().find_map(|day| {
            day.links
                .borrow()
                .iter()
                .find(|h| h.card == card && h.area.contains(at))
                .cloned()
        })
    }

    pub(super) fn draw(
        &self,
        grid: &Grid,
        renderer: &Renderer,
        bounds: Rectangle,
        dark: bool,
        paint: impl FnOnce(&mut Frame),
    ) -> Geometry {
        let mut key = self.key.borrow_mut();
        if key.as_ref().is_none_or(|k| {
            k.scale.to_bits() != grid.display_scale.to_bits()
                || k.origin != bounds.position()
                || k.viewport != grid.viewport
                || k.dark != dark
        }) {
            *key = Some(StyleKey {
                scale: grid.display_scale,
                origin: bounds.position(),
                viewport: grid.viewport,
                dark,
            });
            self.geometry.clear();
            self.clock.clear();
            for day in &self.days {
                day.geometry.clear();
                day.clear_draft();
            }
            *self.stationary.borrow_mut() = None;
        }
        self.geometry.draw(renderer, bounds.size(), paint)
    }
}

impl Grid {
    pub(super) fn paint_grid_background(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        dark: bool,
        colors: &'static crate::style::Colors,
        w: f32,
        hour: f32,
    ) -> Geometry {
        let line = colors.grid;
        let scale = self.display_scale;
        let pixel = 1. / scale;
        let align = |v: f32, origin: f32| ((origin + v) * scale).round() / scale - origin;
        let y_at = |minute| self.viewport.screen(self.scale.fraction_at(minute)) * b.height;

        self.paint_cache.draw(self, renderer, b, dark, |f| {
            // Tiny-skia masks a whole path even for a small repaint.
            // Separate columns keep drag damage local at fractional DPI.
            let radius = crate::view::SHEET_RADIUS - 1.;
            f.fill(
                &Path::rounded_rectangle(
                    Point::ORIGIN,
                    Size::new(align(self.gutter(), b.x), b.height),
                    iced::border::Radius::default().bottom_left(radius),
                ),
                colors.timetable,
            );
            for d in 0..7 {
                let left = align(self.gutter() + d as f32 * w, b.x);
                let right = if d == 6 {
                    b.width
                } else {
                    align(self.gutter() + (d + 1) as f32 * w, b.x)
                };
                let corner = if d == 6 { radius } else { 0. };
                // The epoch starts on Thursday. Sunday can also be column zero.
                let weekend = (self.week.div_euclid(DAY) + 3 + d).rem_euclid(7) >= 5;
                if d == 6 {
                    f.fill(
                        &Path::rounded_rectangle(
                            Point::new(left, 0.),
                            Size::new(right - left, b.height),
                            iced::border::Radius::default().bottom_right(corner),
                        ),
                        colors.day_surface(weekend),
                    );
                } else {
                    f.fill_rectangle(
                        Point::new(left, 0.),
                        Size::new(right - left, b.height),
                        colors.day_surface(weekend),
                    );
                }
                f.fill_rectangle(
                    Point::new(left - pixel, 0.),
                    Size::new(pixel, b.height),
                    if d == 0 { colors.line } else { line },
                );
            }
            let step = if hour >= 28. { 1 } else { 2 };
            let mut prev_label_bottom = f32::NEG_INFINITY;
            let bottom_cap_y = y_at(24 * 60);
            let has_bottom_label = bottom_cap_y >= 0. && bottom_cap_y <= b.height;
            for h in (0..=24).step_by(step) {
                let y = y_at(h * 60);
                if y < 0. || y > b.height {
                    continue;
                }
                let interior = y > 0. && y < b.height;
                let y = align(y.min(b.height - pixel), b.y);
                if interior {
                    f.fill_rectangle(
                        Point::new(self.gutter(), y),
                        Size::new(b.width - self.gutter(), pixel),
                        line,
                    );
                }
                let label_y = if h == 0 && y < 3. {
                    (y - 2.).max(-2.)
                } else if h == 24 && y >= b.height - 9. {
                    b.height - 13.
                } else {
                    (y - 5.).clamp(0., b.height - 14.)
                };
                let collides_prev = h > 0 && h < 24 && label_y < prev_label_bottom;
                let collides_end = h < 24 && has_bottom_label && label_y + 13. > b.height - 13.;
                if !collides_prev && !collides_end {
                    prev_label_bottom = label_y + 13.;
                    f.fill_text(Text {
                        content: self.time(h * 60),
                        position: Point::new(self.gutter() - 10., label_y),
                        align_x: iced::alignment::Horizontal::Right.into(),
                        size: Pixels(11.),
                        font: Font {
                            weight: font::Weight::Semibold,
                            ..Font::with_name("Segoe UI")
                        },
                        color: colors.quiet,
                        ..Default::default()
                    });
                }
            }
        })
    }

    pub(super) fn paint_day_layers(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        fixed: usize,
        layers: &mut Vec<Geometry>,
    ) {
        let w = ctx.col_width;
        // The software renderer damages the full bounds of an invalidated
        // cache. Bound each one to its column, including the outline.
        let day_bounds = |d: usize| Rectangle {
            x: self.gutter() + d as f32 * w - 3.,
            y: 0.,
            width: w,
            height: b.height,
        };
        let stationary_fast = !ctx.live
            && self.ghosts.is_empty()
            && ctx.motion.is_none()
            && self.color_preview.is_none();
        let mut stationary_cache = self.paint_cache.stationary.borrow_mut();
        let stationary_hit = stationary_fast
            && stationary_cache
                .as_ref()
                .is_some_and(|k| k.matches(self, ctx.focus, ctx.selection, b.size(), ctx.dark));
        if stationary_hit {
            for (d, day) in self.paint_cache.days.iter().enumerate() {
                layers.push(
                    day.geometry
                        .draw_with_bounds(renderer, day_bounds(d), |_| {}),
                );
            }
        } else {
            for (d, day) in self.paint_cache.days.iter().enumerate() {
                let base = self.week + d as i64 * DAY;
                let entries = self.day_card_entries(ctx, fixed, base, b.size());
                let mut cards = day.cards.borrow_mut();
                if !cards.iter().copied().eq(entries.iter().map(|(_, k, _)| *k)) {
                    day.geometry.clear();
                    cards.clear();
                    cards.extend(entries.iter().map(|(_, k, _)| *k));
                }
                let paint_day = |frame: &mut Frame| {
                    let mut links = day.links.borrow_mut();
                    links.clear();
                    for (idx, card, note) in &entries {
                        self.paint_card(
                            frame,
                            ctx,
                            *idx,
                            card.coverage,
                            note.as_ref(),
                            Some(&mut links),
                        );
                    }
                };
                if ctx.motion.is_some_and(|m| {
                    m.day == base && cards.iter().any(|c| self.active_at_clock(c.index, base))
                }) {
                    // Rotated corners can cross the day cache's clip.
                    let mut frame = Frame::new(renderer, b.size());
                    paint_day(&mut frame);
                    layers.push(frame.into_geometry());
                } else {
                    layers.push(
                        day.geometry
                            .draw_with_bounds(renderer, day_bounds(d), paint_day),
                    );
                }
            }
            *stationary_cache = stationary_fast.then(|| {
                StationaryKey::capture(self, ctx.focus, ctx.selection, b.size(), ctx.dark)
            });
        }
        self.paint_floating_cards(renderer, b, ctx, fixed, layers);
    }

    fn card_icon_covered(
        &self,
        boxes: &[(usize, Rectangle, i64)],
        idx: usize,
        height: f32,
    ) -> bool {
        let (i, r, day) = boxes[idx];
        if self.icon(self.display_block(i)).is_none() {
            return false;
        }
        let Some(icon) = self
            .viewport
            .visible(r, height)
            .and_then(|r| self.icon_rect(r))
        else {
            return false;
        };
        boxes[idx + 1..]
            .iter()
            .filter(|&&(_, _, other_day)| other_day == day)
            .filter_map(|(_, other, _)| self.viewport.visible(*other, height))
            .any(|other| icon.intersects(&other))
    }

    fn day_card_entries(
        &self,
        ctx: &PaintCtx<'_>,
        fixed: usize,
        base: i64,
        size: Size,
    ) -> Vec<(usize, CardKey, Option<corner::CompactNote>)> {
        let boxes = ctx.boxes;
        let day_indices: Vec<usize> = (0..fixed).filter(|&idx| boxes[idx].2 == base).collect();
        day_indices
            .iter()
            .map(|&idx| {
                let (index, rect, _) = boxes[idx];
                let block = self.display_block(index);
                let hide_note =
                    !ctx.live && self.corner == Some(crate::timetable::Corner(index, base));
                let note = corner::canvas_note(self, boxes, idx, size, ctx.live);
                let overlapping = day_indices
                    .iter()
                    .any(|&other| other != idx && boxes[other].1.intersects(&rect));
                let key = CardKey {
                    index,
                    rect,
                    coverage: Coverage {
                        icon_covered: self.card_icon_covered(boxes, idx, size.height),
                        overlapping,
                    },
                    elapsed: self.elapsed(block),
                    focus: ctx.focus == Some(index) && self.segment.is_none_or(|d| d == base),
                    selected: ctx
                        .selection
                        .contains(&index)
                        .then_some(ctx.selection.len()),
                    hide_note,
                    note_rect: note.as_ref().map(|n| n.compact),
                };
                (idx, key, note)
            })
            .collect()
    }

    fn paint_floating_cards(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        fixed: usize,
        layers: &mut Vec<Geometry>,
    ) {
        let boxes = ctx.boxes;
        let mut f = Frame::new(renderer, b.size());
        let mut f_used = false;
        for idx in fixed..boxes.len() {
            f_used = true;
            let (_, r, day) = boxes[idx];
            let overlapping = boxes.iter().enumerate().any(|(j, (_, other, other_day))| {
                j != idx && *other_day == day && r.intersects(other)
            });
            let note = corner::canvas_note(self, boxes, idx, b.size(), ctx.live);
            self.paint_card(
                &mut f,
                ctx,
                idx,
                Coverage {
                    icon_covered: self.card_icon_covered(boxes, idx, b.height),
                    overlapping,
                },
                note.as_ref(),
                None,
            );
        }
        if f_used {
            layers.push(f.into_geometry());
        }
    }

    pub(super) fn paint_clock(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
    ) -> Vec<Geometry> {
        let w = ctx.col_width;
        let mut clock_layer = Vec::new();
        if self.now < self.week || self.now >= self.week + WEEK {
            return clock_layer;
        }
        let scale = self.display_scale;
        let pixel = ctx.pixel;
        let align = |v: f32, origin: f32| ((origin + v) * scale).round() / scale - origin;
        let y_at = |minute| self.viewport.screen(self.scale.fraction_at(minute)) * b.height;
        let x = self.gutter() + w * ((self.now - self.week) / DAY) as f32;
        let y = align(y_at(self.now.rem_euclid(DAY)), b.y);
        let right = align(x + w, b.x);
        let x = align(x, b.x);
        let blue = ctx.colors.accent;
        // The time indicator changes once a minute. Do not include it
        // in every mouse repaint, especially when it is on a different day.
        let row = Rectangle::new(Point::new(x - 1., y - 5.), Size::new(right - x + 2., 10.));
        if let Some(visible) = row.intersection(&Rectangle::with_size(b.size())) {
            let clock = |frame: &mut Frame| {
                if ctx.motion.is_some() {
                    frame.fill(
                        &Path::rectangle(Point::new(x, y), Size::new(right - x, pixel)),
                        blue,
                    );
                } else {
                    frame.fill_rectangle(Point::new(x, y), Size::new(right - x, pixel), blue);
                }
                frame.fill(
                    &Path::circle(Point::new(x + 4.5, y + pixel / 2.), 3.5),
                    blue,
                );
            };
            if let Some(m) = ctx.motion {
                let mut moving = Frame::new(renderer, b.size());
                moving.with_save(|frame| {
                    m.apply(frame);
                    stroke_bounds(frame, row);
                    clock(frame);
                });
                clock_layer.push(moving.into_geometry());
            } else {
                clock_layer.push(
                    self.paint_cache
                        .clock
                        .draw_with_bounds(renderer, visible, clock),
                );
            }
        }
        clock_layer
    }
}

pub(super) fn paint_empty_week_hint(
    f: &mut Frame,
    gutter: f32,
    width: f32,
    height: f32,
    y_9am: f32,
    dark: bool,
    colors: &crate::style::Colors,
) -> bool {
    let x = gutter + (width - gutter - 234.) / 2.;
    let y = y_9am - 25.;
    if y < 0. || y + 50. >= height {
        return false;
    }
    let area = Rectangle::new(Point::new(x, y), Size::new(234., 50.));
    stroke_bounds(f, area);
    let plate = Path::rounded_rectangle(area.position(), area.size(), 7.into());
    f.fill(
        &plate,
        if dark {
            colors.quiet_surface
        } else {
            Color::WHITE
        },
    );
    label(
        f,
        "Your week is open".into(),
        Point::new(x + 62., y + 5.),
        14.,
        true,
        colors.text,
        None,
    );
    label(
        f,
        "Drag on a day to schedule an activity.".into(),
        Point::new(x + 17., y + 26.),
        12.,
        false,
        colors.text.scale_alpha(0.82),
        None,
    );
    true
}
