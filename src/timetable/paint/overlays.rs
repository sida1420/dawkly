use super::super::corner;
use super::grid::{paint_empty_week_hint, DraftKey};
use super::{label, layout, stroke_bounds, Labels, PaintCtx};
use crate::timetable::{Drag, DropPlan, Grid, Mode, Pointer, DAY};
use iced::keyboard;
use iced::widget::canvas::{self, Frame, Geometry, Path};
use iced::{Color, Point, Rectangle, Renderer, Size};

impl Grid {
    pub(super) fn paint_slot_and_hover(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        state: &Pointer,
        pointer: Option<Point>,
        layers: &mut Vec<Geometry>,
    ) {
        let mut f = Frame::new(renderer, b.size());
        let mut f_used = false;
        let y_at = |minute| self.viewport.screen(self.scale.fraction_at(minute)) * b.height;

        if let Some(slot) = self
            .slot
            .filter(|_| state.drag.is_none() && self.ghosts.is_empty())
        {
            f_used = true;
            self.paint_slot_indicator(&mut f, b, ctx, slot);
        }
        if state.drag.is_none() && state.ruler.is_none() && self.ghosts.is_empty() {
            if self.blocks.is_empty() && self.slot.is_none() {
                f_used |= paint_empty_week_hint(
                    &mut f,
                    self.gutter(),
                    b.width,
                    b.height,
                    y_at(9 * 60),
                    ctx.dark,
                    ctx.colors,
                );
            }
            let hovered = pointer.and_then(|p| self.hit(b, p));
            if let Some(hovered) = hovered {
                f_used |= self.paint_hover_handles(&mut f, b, ctx, hovered);
            }
            let time_width = if self.twelve { 50. } else { 28. };
            if let Some(pt) = pointer.filter(|p| {
                p.x >= self.gutter() && p.x + 14. + time_width <= b.width && hovered.is_none()
            }) {
                f_used = true;
                self.paint_pointer_time(&mut f, b, ctx, pt, time_width);
            }
        }
        if f_used {
            layers.push(f.into_geometry());
        }
    }

    fn paint_slot_indicator(&self, f: &mut Frame, b: Rectangle, ctx: &PaintCtx<'_>, slot: i64) {
        let w = ctx.col_width;
        let scale = self.display_scale;
        let align = |v: f32, origin: f32| ((origin + v) * scale).round() / scale - origin;
        let y = align(
            self.viewport
                .screen(self.scale.fraction_at(slot.rem_euclid(DAY)))
                * b.height,
            b.y,
        );
        let x = self.gutter() + w * ((slot - self.week) / DAY) as f32;
        f.fill_rectangle(
            Point::new(x - 2., y - 2.),
            Size::new(w + 4., 5.),
            Color::TRANSPARENT,
        );
        let mut left = align(x, b.x);
        let end = align(x + w, b.x);
        while left < end {
            f.fill_rectangle(
                Point::new(left, y),
                Size::new((end - left).min(3.), ctx.pixel),
                ctx.colors.accent.scale_alpha(0.55),
            );
            left += 6.;
        }
    }

    fn paint_hover_handles(
        &self,
        f: &mut Frame,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        hovered: (usize, Rectangle, i64),
    ) -> bool {
        let (idx, rect, base) = hovered;
        let block = &self.blocks[idx];
        if rect.height < 18. || (self.selected.len() > 1 && self.selected.contains(&idx)) {
            return false;
        }
        let scale = self.display_scale;
        let width = (rect.width * 0.35).min(24.);
        let x = rect.x + (rect.width - width) * 0.5;
        // Snap the shared thickness once. At 125% two logical units
        // straddle 2.5 pixels, so snapping each edge can give unequal bars.
        // Stay within the card's edge padding, outside its note.
        let thickness = (2. * scale).floor().max(1.) / scale;
        let top = ((rect.y + b.y + 3.) * scale).floor() / scale - b.y - thickness;
        let bottom = ((rect.y + b.y + rect.height - 3.) * scale).ceil() / scale - b.y;
        let mut drawn = false;
        for (y, active) in [
            (top, block.start >= base),
            (bottom, block.end <= base + DAY),
        ] {
            if !active {
                continue;
            }
            let handle = Rectangle::new(Point::new(x, y), Size::new(width, thickness));
            let above = ctx
                .boxes
                .iter()
                .rev()
                .take_while(|(i, _, day)| (*i, *day) != (idx, base))
                .filter_map(|(_, other, _)| self.viewport.visible(*other, b.height));
            let draw = |f: &mut Frame, part: Rectangle| {
                stroke_bounds(f, part);
                if let Some(m) = ctx.motion.filter(|_| self.active_at_clock(idx, base)) {
                    f.with_save(|f| {
                        m.apply(f);
                        f.fill(
                            &Path::rectangle(part.position(), part.size()),
                            ctx.colors.text.scale_alpha(0.66),
                        );
                    });
                } else {
                    f.fill_rectangle(
                        part.position(),
                        part.size(),
                        ctx.colors.text.scale_alpha(0.66),
                    );
                }
            };
            match corner::clip::exposed(handle, above) {
                None => {
                    drawn = true;
                    draw(f, handle);
                }
                Some(parts) => {
                    for part in parts {
                        drawn = true;
                        draw(f, part);
                    }
                }
            }
        }
        drawn
    }

    fn paint_pointer_time(
        &self,
        f: &mut Frame,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        pt: Point,
        time_width: f32,
    ) {
        let (_, minute) = self.point_time(pt, b.size());
        let m = self.snap_minute(minute).clamp(0, DAY - self.snap);
        let mut time = self.time(m);
        if time.starts_with('0') {
            time.remove(0);
        }
        let pos = Point::new(pt.x + 14., (pt.y - 7.).clamp(0., (b.height - 14.).max(0.)));
        // Fractional DPI can rasterize a glyph just outside Iced's text bounds.
        // Include the fringe in the damage region when the time moves or disappears.
        f.fill_rectangle(
            Point::new(pos.x - 2., pos.y - 2.),
            Size::new(time_width + 4., 18.),
            Color::TRANSPARENT,
        );
        label(f, time, pos, 10., false, ctx.colors.text, None);
    }

    pub(super) fn paint_drag_overlays(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        drag: Option<&Drag>,
        modifiers: keyboard::Modifiers,
    ) -> Vec<Geometry> {
        let mut gesture = Vec::new();
        let Some(d) = drag else {
            return gesture;
        };
        if d.mode == Mode::Move {
            return gesture;
        }
        let tint = ctx.colors.accent.scale_alpha(0.30);
        if d.mode == Mode::Select {
            let mut f = Frame::new(renderer, b.size());
            let rect = d.area();
            stroke_bounds(&mut f, rect);
            f.fill_rectangle(rect.position(), rect.size(), tint);
            gesture.push(f.into_geometry());
            return gesture;
        }
        let Some(plan) = self.proposal(d, b.size(), modifiers) else {
            return gesture;
        };
        let (start, end) = match plan {
            DropPlan::Create(a, b) | DropPlan::Resize(_, a, b) => (a, b),
            _ => unreachable!(),
        };
        let current = if d.mode == Mode::Create {
            d.current
        } else {
            d.origin
        };
        let day = self
            .point_time(current, b.size())
            .0
            .div_euclid(DAY)
            .clamp(start.div_euclid(DAY), (end - 1).div_euclid(DAY))
            * DAY;
        if d.mode == Mode::Create {
            return self.paint_create_overlays(renderer, b, ctx, (start, end), day);
        }
        self.paint_resize_overlays(renderer, b, ctx, (start, end), day)
    }

    fn paint_create_overlays(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        (start, end): (i64, i64),
        day: i64,
    ) -> Vec<Geometry> {
        let mut gesture = Vec::new();
        // Keep 7 fixed slots so backwards multi-day drags never shift indices in
        // damage::list, and fold the duration guide into the active day's cache so
        // tiny-skia only processes one merged damage region and one Geometry group.
        for n in 0..7 {
            let base = self.week + n * DAY;
            let layer = &self.paint_cache.days[n as usize];
            let visible = (start < base + DAY && end > base)
                .then(|| {
                    let rect = layout::draft_rect(self, self.surface(b.size()), base, start, end);
                    self.viewport.visible(rect, b.height)
                })
                .flatten();
            if let Some(r) = visible {
                let from = (start - base).max(0);
                let until = (end - base).min(DAY);
                let guide_minutes = (base == day).then_some(end - start);
                let key = Some(DraftKey {
                    from,
                    until,
                    twelve: self.twelve,
                    dark: ctx.dark,
                    guide: guide_minutes,
                });
                if layer.draft_key.replace(key) != key {
                    layer.draft.clear();
                }
                let bounds = draft_bounds(r, b, guide_minutes);
                gesture.push(layer.draft.draw_with_bounds(renderer, bounds, |f| {
                    draft(
                        f,
                        r,
                        format!("{} - {}", self.time(from), self.time(until)),
                        ctx.dark,
                        &self.paint_cache.labels,
                    );
                    if let Some(minutes) = guide_minutes {
                        let top = r.y.max(0.);
                        let bottom = (r.y + r.height).min(b.height);
                        duration_guide(
                            f,
                            (r.x + r.width + 2.).min(b.width - 2.),
                            top..bottom,
                            minutes,
                            &self.paint_cache.labels,
                            ctx,
                            false,
                        );
                    }
                }));
            } else {
                if layer.draft_key.replace(None).is_some() {
                    layer.draft.clear();
                }
                gesture.push(
                    layer
                        .draft
                        .draw_with_bounds(renderer, Rectangle::default(), |_| {}),
                );
            }
        }
        gesture
    }

    fn paint_resize_overlays(
        &self,
        renderer: &Renderer,
        b: Rectangle,
        ctx: &PaintCtx<'_>,
        (start, end): (i64, i64),
        day: i64,
    ) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, b.size());
        for n in 0..7 {
            let base = self.week + n * DAY;
            if start >= base + DAY || end <= base {
                continue;
            }
            let rect = layout::draft_rect(self, self.surface(b.size()), base, start, end);
            let Some(r) = self.viewport.visible(rect, b.height) else {
                continue;
            };
            if base == day {
                let top = r.y.max(0.);
                let bottom = (r.y + r.height).min(b.height);
                duration_guide(
                    &mut f,
                    (r.x + r.width + 2.).min(b.width - 2.),
                    top..bottom,
                    end - start,
                    &self.paint_cache.labels,
                    ctx,
                    true,
                );
            }
        }
        vec![f.into_geometry()]
    }
}

fn draft_bounds(r: Rectangle, b: Rectangle, guide_minutes: Option<i64>) -> Rectangle {
    let mut bounds = r.expand(2.);
    if let Some(minutes) = guide_minutes {
        let top = r.y.max(0.);
        let bottom = (r.y + r.height).min(b.height);
        let right = (r.x + r.width + 2.).min(b.width - 2.);
        let width = crate::editor::duration(minutes).len() as f32 * 6.5 + 12.;
        let left = (r.x - 2.).min((right - width - 2.).max(0.)).max(0.);
        let top_b = (top - 25.).max(0.);
        let bottom_b = (bottom + 27.).min(b.height);
        let guide_box = Rectangle::new(
            Point::new(left, top_b),
            Size::new((right + 6. - left).max(1.), (bottom_b - top_b).max(1.)),
        );
        bounds = bounds.union(&guide_box);
    }
    bounds
}

pub(super) fn draft(f: &mut Frame, r: Rectangle, interval: String, dark: bool, labels: &Labels) {
    let colors = crate::style::colors(dark);
    let radius = (r.height / 4.).min(6.).min(r.width * 0.5);
    let path = Path::rounded_rectangle(r.position(), r.size(), radius.into());
    f.fill(&path, colors.soft.scale_alpha(0.45));
    // Batch axis-aligned 1px dash spans into thin edge paths to avoid both
    // Path::dash tessellation and hundreds of separate fill_path calls.
    let inset = radius.min(2.);
    let x0 = r.x + inset;
    let x1 = r.x + r.width - inset;
    if x0 < x1 {
        let top_dashes = Path::new(|p| {
            let mut x = x0;
            while x < x1 {
                p.rectangle(Point::new(x, r.y), Size::new((x1 - x).min(3.), 1.));
                x += 5.;
            }
        });
        f.fill(&top_dashes, colors.accent);
        if r.height > 1. {
            let bottom_dashes = Path::new(|p| {
                let mut x = x0;
                while x < x1 {
                    p.rectangle(
                        Point::new(x, r.y + r.height - 1.),
                        Size::new((x1 - x).min(3.), 1.),
                    );
                    x += 5.;
                }
            });
            f.fill(&bottom_dashes, colors.accent);
        }
    }
    let y0 = r.y + inset;
    let y1 = r.y + r.height - inset;
    if y0 < y1 {
        let left_dashes = Path::new(|p| {
            let mut y = y0;
            while y < y1 {
                p.rectangle(Point::new(r.x, y), Size::new(1., (y1 - y).min(3.)));
                y += 5.;
            }
        });
        f.fill(&left_dashes, colors.accent);
        if r.width > 1. {
            let right_dashes = Path::new(|p| {
                let mut y = y0;
                while y < y1 {
                    p.rectangle(
                        Point::new(r.x + r.width - 1., y),
                        Size::new(1., (y1 - y).min(3.)),
                    );
                    y += 5.;
                }
            });
            f.fill(&right_dashes, colors.accent);
        }
    }
    if r.height >= 14. {
        let pad = ((r.height - 14.) / 2.).min(5.);
        label(
            f,
            interval,
            Point::new(r.x + radius + 1., r.y + pad),
            11.,
            true,
            colors.accent_ink,
            Some((labels, r.x + r.width - 1.)),
        );
    }
}

fn duration_guide(
    f: &mut Frame,
    right: f32,
    span: std::ops::Range<f32>,
    minutes: i64,
    labels: &Labels,
    ctx: &PaintCtx<'_>,
    pad_damage: bool,
) {
    let colors = ctx.colors;
    let canvas_size = ctx.size;
    let accent = colors.accent;
    let (top, bottom) = (span.start, span.end);
    if pad_damage {
        f.fill_rectangle(
            Point::new(right - 5., top - 2.),
            Size::new(11., (bottom - top).max(0.) + 4.),
            Color::TRANSPARENT,
        );
    }
    f.fill_rectangle(Point::new(right, top), Size::new(1., bottom - top), accent);
    for y in [top, (bottom - 1.).max(top)] {
        f.fill_rectangle(Point::new(right - 3., y), Size::new(7., 1.), accent);
    }
    let duration = crate::editor::duration(minutes);
    let width = duration.len() as f32 * 6.5 + 12.;
    let y = if top >= 23. {
        top - 23.
    } else if bottom + 23. < canvas_size.height {
        bottom + 2.
    } else {
        // A full-height segment leaves no outside margin. Keep the range
        // on the first line and the total below it.
        top + 23.
    };
    let pos = Point::new((right - width).max(1.), y);
    let rect = Path::rounded_rectangle(pos, Size::new(width, 21.), 5.into());
    // Enclose the antialiased border in the dirty region as the guide moves.
    if pad_damage {
        f.fill_rectangle(
            Point::new(pos.x - 2., pos.y - 2.),
            Size::new(width + 4., 25.),
            Color::TRANSPARENT,
        );
    }
    f.fill(&rect, colors.surface);
    f.stroke(
        &rect,
        canvas::Stroke::default()
            .with_width(1.)
            .with_color(colors.line),
    );
    label(
        f,
        duration,
        Point::new(pos.x + 6., pos.y + 3.),
        12.,
        true,
        colors.text,
        // Keep glyph damage local instead of invalidating an unbounded text layer.
        Some((labels, canvas_size.width)),
    );
}
