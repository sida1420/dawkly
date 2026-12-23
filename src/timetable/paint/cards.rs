use super::super::corner;
use super::grid::Coverage;
use super::links::{paint_description, DescriptionArgs};
use super::overlays::draft;
use super::{label, layout, stroke_bounds, PaintCtx};
use crate::timetable::{Grid, Preview};
use iced::widget::canvas::{self, Frame, Path, Text};
use iced::{Color, Pixels, Point, Rectangle, Size};

// The inset accent follows the same two left corners as the card. The
// inner curve is shifted by the stripe width.
fn accent_path(r: Rectangle, radius: f32) -> Path {
    let x = r.x;
    let y = r.y;
    let bottom = y + r.height;
    let width = 3_f32.min((r.width - radius).max(0.));
    if radius <= 0.01 {
        return Path::rectangle(
            Point::new(x, y),
            Size::new(width.max(3_f32.min(r.width)), r.height),
        );
    }
    let edge = x + width;
    Path::new(|p| {
        p.move_to(Point::new(x + radius, y));
        p.arc_to(Point::new(x, y), Point::new(x, bottom), radius);
        p.arc_to(
            Point::new(x, bottom),
            Point::new(x + radius, bottom),
            radius,
        );
        p.line_to(Point::new(edge + radius, bottom));
        p.arc_to(Point::new(edge, bottom), Point::new(edge, y), radius);
        p.arc_to(Point::new(edge, y), Point::new(edge + radius, y), radius);
        p.close();
    })
}

impl Grid {
    pub(super) fn paint_card(
        &self,
        f: &mut Frame,
        ctx: &PaintCtx<'_>,
        idx: usize,
        coverage: Coverage,
        note: Option<&corner::CompactNote>,
        links: Option<&mut Vec<crate::timetable::HoveredLink>>,
    ) {
        let boxes = ctx.boxes;
        let colors = ctx.colors;
        let (i, r, base) = boxes[idx];
        let Some(r) = self.viewport.visible(r, ctx.size.height) else {
            return;
        };
        if r.width <= 0. || r.height <= 0. {
            return;
        }
        let c = self.display_block(i);
        let ghost = i >= self.blocks.len();
        let unassigned = ghost && c.id.is_empty() && c.standalone();
        if unassigned && self.name(c).is_empty() {
            stroke_bounds(f, r);
            draft(
                f,
                r,
                self.interval(c, base),
                ctx.dark,
                &self.paint_cache.labels,
            );
            return;
        }
        let movement = ctx.motion.filter(|_| self.active_at_clock(i, base));
        if let Some(m) = movement {
            f.push_transform();
            m.apply(f);
            stroke_bounds(f, r);
        }
        let mut icon_text = None;
        let mut note_text = None;
        let accent = if unassigned {
            colors.accent
        } else {
            self.color_for(c).parse::<Color>().unwrap_or(colors.accent)
        };
        let mix = |base: Color, t: f32| {
            Color::from_rgb(
                base.r * (1. - t) + accent.r * t,
                base.g * (1. - t) + accent.g * t,
                base.b * (1. - t) + accent.b * t,
            )
        };
        let tint = if ctx.dark { 0.245 } else { 0.15 };
        let ink = if ctx.dark {
            colors.text
        } else {
            mix(colors.text, 0.2)
        };
        let radius = (r.height / 3.).min(5.).min(r.width * 0.5);
        let rect = Path::rounded_rectangle(r.position(), r.size(), radius.into());
        let (selected, count) = match self.preview_kind {
            Preview::Drag { selected } if ghost => (i - self.blocks.len() < selected, selected),
            _ => (ctx.selection.contains(&i), ctx.selection.len()),
        };
        let faded = ghost && matches!(self.preview_kind, Preview::Normal | Preview::Break(_));
        let moving = ghost && ctx.live;
        // A selected card is the reference, even in the middle of a stack.
        // Live drag previews retain their separate see-through treatment.
        let dim = if moving && selected {
            boxes[..idx]
                .iter()
                .any(|(_, other, _)| boxes[idx].1.intersects(other))
        } else {
            !ghost
                && !selected
                && ctx.focus != Some(i)
                && (!ctx.selection.is_empty() || ctx.focus.is_some())
                && boxes[..idx].iter().any(|(j, other, _)| {
                    (ctx.selection.contains(j) || ctx.focus == Some(*j))
                        && boxes[idx].1.intersects(other)
                })
        };
        let opacity = if dim {
            0.8
        } else if faded {
            0.62
        } else {
            1.
        };
        // Mute the paint, not the whole layer: past cards must still occlude cards underneath.
        let past = !ghost && !selected && ctx.focus != Some(i) && self.elapsed(c);
        let body = mix(colors.timetable, if past { tint * 0.55 } else { tint });
        let strength = if past { 0.76 } else { 1. };
        let icon_ink = ink.scale_alpha(opacity);
        let ink = icon_ink.scale_alpha(strength);
        let accent = accent.scale_alpha(opacity * strength);
        let outline_overlap = coverage.overlapping && !unassigned && !(ghost && !moving);
        if ghost || selected || ctx.focus == Some(i) || outline_overlap {
            stroke_bounds(f, r);
        }
        // Only the grabbed cards are selected. Displaced neighbours
        // use their ordinary fill even while their positions are live.
        if ghost && !moving {
            f.fill(
                &rect,
                if unassigned {
                    colors.soft.scale_alpha(0.45)
                } else {
                    accent.scale_alpha(0.27)
                },
            );
            if !selected {
                let mut stroke = canvas::Stroke::default().with_color(accent).with_width(1.);
                if faded || unassigned {
                    stroke.line_dash.segments = &[4., 3.];
                }
                f.stroke(&rect, stroke);
            }
        } else {
            f.fill(&rect, body.scale_alpha(opacity));
        }
        if !unassigned {
            f.fill(&accent_path(r, radius), accent);
        }
        let focused_here =
            ctx.focus == Some(i) && !selected && self.segment.is_none_or(|d| d == base);
        if outline_overlap && !selected && !focused_here {
            f.stroke(
                &rect,
                canvas::Stroke::default()
                    .with_color(colors.line.scale_alpha(opacity))
                    .with_width(1.),
            );
        }
        if focused_here {
            f.stroke(
                &rect,
                canvas::Stroke::default()
                    .with_color(colors.accent)
                    .with_width(1.),
            );
        }
        if selected {
            let outline = if count == 1 { accent } else { colors.accent };
            f.stroke(
                &rect,
                canvas::Stroke::default().with_color(outline).with_width(1.),
            );
        }
        if let Some(icon_bounds) = self.icon_rect(r) {
            let right = Some((&self.paint_cache.labels, r.x + r.width - 2.));
            let (title, _) = layout::offsets(r.height as f64, self.times);
            let pad = 4. + title as f32;
            let (icon, repeat, _) = self.heading(c, r.width);
            let mut x = r.x + 7.;
            if let Some(key) = icon {
                // Iced composites color glyphs after paths. Suppress an icon
                // behind a higher card instead of drawing through that card.
                // Color emoji use a higher baseline than the Segoe UI title paths.
                let pos = icon_bounds.position();
                if pos.y >= 0.
                    && pos.y + 14. <= ctx.size.height.min(r.y + r.height)
                    && !coverage.icon_covered
                {
                    icon_text = Some((
                        icon_bounds.center(),
                        Text {
                            content: key.into(),
                            font: crate::editor::emoji_font(key),
                            shaping: iced::widget::text::Shaping::Advanced,
                            position: pos,
                            size: Pixels(12.),
                            color: icon_ink,
                            ..Text::default()
                        },
                    ));
                }
                x += 18.;
            }
            label(
                f,
                format!("{}{}", self.name(c), if repeat { " ↻" } else { "" }),
                Point::new(x, r.y + pad),
                12.,
                true,
                ink,
                right,
            );
            let (display_desc, mapped_links) = c
                .profile
                .description
                .as_deref()
                .map(|s| crate::editor::format_description_links(s, self.compact_links))
                .unwrap_or_default();
            let underline = r.y + pad + 14.;
            if underline + ctx.pixel <= r.y + r.height && !mapped_links.is_empty() {
                let width = corner::text_bounds(self.name(c), f32::INFINITY, 12, true).width;
                let visible = width.min(r.x + r.width - 2. - x);
                if visible > 0. {
                    f.fill_rectangle(Point::new(x, underline), Size::new(visible, ctx.pixel), ink);
                }
            }
            if let Some(y) = self.time_row(r.height) {
                label(
                    f,
                    self.interval(c, base),
                    Point::new(r.x + 7., r.y + y),
                    10.,
                    false,
                    colors.secondary.scale_alpha(opacity * strength),
                    right,
                );
            }
            if let Some(y) = self.description_row(c, r.height) {
                paint_description(
                    f,
                    DescriptionArgs {
                        r,
                        card: i,
                        y,
                        description_end: self.description_end(c, r.height),
                        display_desc: &display_desc,
                        mapped_links,
                        ink,
                        pixel: ctx.pixel,
                        ghost,
                    },
                    links,
                );
            }
        }
        if let Some(note) = note {
            let vector_text = movement.is_none() && !corner::has_color_glyph(&note.label);
            note_text = corner::paint_compact_note(f, note, vector_text, &self.paint_cache.labels)
                .map(|text| (note.compact.center(), text));
        }
        if movement.is_some() {
            f.pop_transform();
        }
        for (center, text) in icon_text.into_iter().chain(note_text) {
            if let Some(m) = movement {
                m.draw_text(f, center, text);
            } else {
                f.fill_text(text);
            }
        }
    }
}

#[test]
fn stripe_follows_both_corners() {
    use iced::{Font, Renderer};
    use iced_core::renderer::Headless;
    use iced_graphics::geometry::Renderer as _;
    for height in [12, 134] {
        let mut renderer = Renderer::new(Font::default(), Pixels(14.));
        let mut frame = Frame::new(&renderer, Size::new(64., 150.));
        let r = Rectangle::new(Point::new(5., 5.), Size::new(52., height as f32));
        frame.fill(&accent_path(r, (r.height / 3.).min(5.)), Color::WHITE);
        renderer.draw_geometry(frame.into_geometry());
        let pixels = renderer.screenshot(Size::new(64, 150), 1., Color::BLACK);
        let at = |x: usize, y: usize| pixels[(64 * (y + 5) + x + 5) * 4];
        let h = height as usize;
        for y in [0, h - 1] {
            assert!(at(0, y) < 32);
            assert!(at(4, y) > 128);
        }
        assert!(at(0, h / 2) > 220 && at(2, h / 2) > 220 && at(3, h / 2) < 32);
    }
}
