//! Drawing uses the same zoomed day segments as hit testing.
use super::{layout, Grid, Mode, Pointer, DAY, WEEK};
use iced::widget::canvas::{self, Frame, Geometry, Path, Text};
use iced::{font, Color, Font, Pixels, Point, Rectangle, Renderer, Size};
// The vector text paths are expensive. Keep the stationary layer through hover,
// typing, drag previews and clock ticks. Data edits replace it in Grid::refresh.
#[derive(Default)]
pub(super) struct Background {
    geometry: canvas::Cache,
    days: [DayLayer; 7],
    clock: canvas::Cache,
    pub(super) labels: Labels,
    pub(super) clock_overlay: Overlay,
    pub(super) gesture: Overlay,
    key: std::cell::RefCell<Option<StyleKey>>,
    stationary: std::cell::RefCell<Option<StationaryKey>>,
}
// The input canvas owns the pointer. Its final, transient geometry is
// consumed in the same draw pass after the card widgets, below app popups.
#[derive(Default)]
pub(super) struct Overlay(std::cell::Cell<Vec<Geometry>>);

impl canvas::Program<crate::Message> for Overlay {
    type State = ();
    fn draw(
        &self,
        _: &(),
        _: &Renderer,
        _: &iced::Theme,
        _: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<Geometry> {
        self.0.take()
    }
}
pub(super) struct Scene {
    cards: Vec<Geometry>,
    clock: Vec<Geometry>,
    gesture: Vec<Geometry>,
}

impl Scene {
    pub(super) fn split(self, cache: &Background) -> Vec<Geometry> {
        cache.clock_overlay.0.set(self.clock);
        cache.gesture.0.set(self.gesture);
        self.cards
    }
}
#[cfg(test)]
impl IntoIterator for Scene {
    type Item = Geometry;
    type IntoIter = std::vec::IntoIter<Geometry>;
    fn into_iter(mut self) -> Self::IntoIter {
        self.cards.extend(self.clock);
        self.cards.extend(self.gesture);
        self.cards.into_iter()
    }
}
#[derive(Clone, Copy, PartialEq)]
struct DraftKey {
    from: i64,
    until: i64,
    twelve: bool,
    dark: bool,
    guide: Option<i64>,
}
#[derive(Default)]
struct DayLayer {
    draft: canvas::Cache,
    draft_key: std::cell::Cell<Option<DraftKey>>,
    cards: std::cell::RefCell<Vec<CardKey>>,
    links: std::cell::RefCell<Vec<super::HoveredLink>>,
    geometry: canvas::Cache,
}
impl DayLayer {
    fn clear_draft(&self) {
        self.draft.clear();
        self.draft_key.set(None);
    }
}
#[derive(Clone, Copy, PartialEq)]
struct CardKey {
    index: usize,
    rect: Rectangle,
    coverage: Coverage,
    elapsed: bool,
    focus: bool,
    selected: Option<usize>,
    hide_note: bool,
    note_rect: Option<Rectangle>,
}
#[derive(PartialEq)]
struct StyleKey {
    scale: f32,
    origin: Point,
    viewport: super::Viewport,
    dark: bool,
}
#[derive(PartialEq)]
struct StationaryKey {
    week: i64,
    generation: u64,
    now: i64,
    focus: Option<usize>,
    segment: Option<i64>,
    selected: Vec<usize>,
    corner: Option<super::Corner>,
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
struct Coverage {
    icon_covered: bool,
    overlapping: bool,
}

struct PaintCtx<'a> {
    boxes: &'a [(usize, Rectangle, i64)],
    size: Size,
    dark: bool,
    colors: &'static crate::style::Colors,
    pixel: f32,
    focus: Option<usize>,
    selection: &'a [usize],
    motion: Option<super::wiggle::Motion>,
    live: bool,
}
impl Background {
    pub(super) fn link_hit_at(&self, card: usize, at: Point) -> Option<super::HoveredLink> {
        self.days.iter().find_map(|day| {
            day.links
                .borrow()
                .iter()
                .find(|h| h.card == card && h.area.contains(at))
                .cloned()
        })
    }
    fn draw(
        &self,
        grid: &Grid,
        renderer: &Renderer,
        bounds: Rectangle,
        dark: bool,
        paint: impl FnOnce(&mut Frame),
    ) -> Geometry {
        let mut key = self.key.borrow_mut();
        if key.as_ref().is_none_or(|k| {
            k.scale != grid.display_scale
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
// Canvas text defaults to word-only wrapping. Materialize the visible lines
// from the same paragraph engine so URLs and long words wrap too.
pub(super) fn paragraph(
    content: &str,
    bounds: Size,
    size: f32,
    line_height: iced_core::text::LineHeight,
    bold: bool,
) -> iced_graphics::text::Paragraph {
    use iced_core::text::{Paragraph as _, Wrapping};
    iced_graphics::text::Paragraph::with_text(iced_core::text::Text {
        content,
        bounds,
        size: Pixels(size),
        line_height,
        font: Font {
            weight: if bold {
                font::Weight::Bold
            } else {
                font::Weight::Normal
            },
            ..Font::with_name("Segoe UI")
        },
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: iced_core::text::Shaping::Advanced,
        wrapping: Wrapping::WordOrGlyph,
    })
}

fn description_lines<'a>(
    content: &str,
    links: impl Iterator<Item = (std::ops::Range<usize>, url::Url, &'a str)>,
    width: f32,
    height: f32,
    mut hit: impl FnMut(Rectangle, &url::Url, &str),
) -> String {
    let paragraph = paragraph(
        content,
        Size::new(width, height),
        11.,
        iced_core::text::LineHeight::Absolute(Pixels(14.)),
        false,
    );
    let mut links = links.peekable();
    let mut starts = content.match_indices('\n').map(|(i, _)| i + 1);
    let mut offset = 0;
    let mut line = 0;
    let mut result = String::new();
    for (index, run) in paragraph.buffer().layout_runs().enumerate() {
        if run.line_top + 13. > height {
            break;
        }
        if index > 0 {
            result.push('\n');
        }
        let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
        let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
        result.push_str(&run.text[start..end]);
        // Keep the underline and click area on the same wrapped glyphs.
        while line < run.line_i {
            offset = starts.next().unwrap_or(content.len());
            line += 1;
        }
        // Both streams are ordered. A wrapped link stays current until its last row.
        while let Some((range, url, raw)) = links.peek() {
            if range.start >= offset + end {
                break;
            }
            if range.end <= offset + start {
                links.next();
                continue;
            }
            let mut x = width;
            let mut right = 0_f32;
            for glyph in run.glyphs {
                if range.contains(&(offset + glyph.start)) {
                    x = x.min(glyph.x);
                    right = right.max(glyph.x + glyph.w);
                }
            }
            if right > x {
                hit(
                    Rectangle::new(
                        Point::new(x, run.line_top),
                        Size::new(right.min(width) - x, 13.),
                    ),
                    url,
                    raw,
                );
            }
            if range.end > offset + end {
                break;
            }
            links.next();
        }
    }
    result
}

#[test]
fn wrapped_link_hits_follow_the_visible_rows() {
    let content = "📚\n\nexample.com/long/path/that/wraps\nnext.org";
    let mut hits = Vec::new();
    description_lines(
        content,
        crate::platform::links::ranges(content).map(|(r, u)| (r, u, "")),
        76.,
        300.,
        |area, url, _| {
            hits.push((area.y, url.host_str().unwrap().to_owned()));
        },
    );
    assert!(hits.len() >= 3);
    assert!(hits.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert_eq!(hits.pop().unwrap().1, "next.org");
    assert!(hits.iter().all(|(_, host)| host == "example.com"));
}

#[test]
fn long_description_wraps_inside_the_available_rows() {
    let word = "e".repeat(70);
    let lines = description_lines(&word, std::iter::empty(), 80., 140., |_, _, _| {});
    assert!(lines.lines().count() > 1);
    assert_eq!(lines.replace('\n', ""), word);
    assert_eq!(
        description_lines(&word, std::iter::empty(), 80., 28., |_, _, _| {})
            .lines()
            .count(),
        2
    );
    assert_eq!(
        description_lines("one\ntwo", std::iter::empty(), 80., 28., |_, _, _| {}),
        "one\ntwo"
    );
}

// Tiny-skia computes damage from the path centerline, excluding the outer stroke.
fn stroke_bounds(f: &mut Frame, r: Rectangle) {
    let area = r.expand(2.);
    f.fill_rectangle(area.position(), area.size(), Color::TRANSPARENT);
}

// Rebuilding a day during a drag otherwise shapes every unchanged title and
// time again. Store paths relative to Point::ORIGIN and translate on draw.
#[derive(Default)]
pub(super) struct Labels(std::cell::RefCell<std::collections::HashMap<LabelKey, Vec<Path>>>);
#[derive(Hash, Eq, PartialEq)]
struct LabelKey {
    content: String,
    size_bits: u32,
    bold: bool,
    line_height_abs: bool,
    line_height_bits: u32,
}

impl Labels {
    pub(super) fn draw(&self, f: &mut Frame, text: Text, right: f32, bottom: Option<f32>) {
        let bold = text.font.weight == font::Weight::Bold;
        let size_bits = text.size.0.to_bits();
        let (line_height_abs, line_height_bits) = match text.line_height {
            iced_core::text::LineHeight::Absolute(Pixels(h)) => (true, h.to_bits()),
            iced_core::text::LineHeight::Relative(r) => (false, r.to_bits()),
        };
        let pos = text.position;
        let max_x = right - pos.x;
        let max_y = bottom.map(|b| b - pos.y);
        let color = text.color;
        let within = |path: &Path| {
            path.raw().iter().all(|event| {
                let p = event.to();
                p.x <= max_x && max_y.is_none_or(|y| p.y <= y)
            })
        };
        let mut entries = self.0.borrow_mut();
        let key = LabelKey {
            content: text.content.clone(),
            size_bits,
            bold,
            line_height_abs,
            line_height_bits,
        };
        if let Some(paths) = entries.get(&key) {
            f.with_save(|f| {
                f.translate(iced::Vector::new(pos.x, pos.y));
                for path in paths {
                    if within(path) {
                        f.fill(path, color);
                    }
                }
            });
            return;
        }
        let origin_text = Text {
            position: Point::ORIGIN,
            color: Color::WHITE,
            ..text
        };
        let mut paths = Vec::new();
        f.with_save(|f| {
            f.translate(iced::Vector::new(pos.x, pos.y));
            origin_text.draw_with(|path, _| {
                if within(&path) {
                    f.fill(&path, color);
                }
                if paths.len() <= 64 {
                    paths.push(path);
                }
            });
        });
        if paths.len() <= 64 && key.content.len() <= 256 {
            if entries.len() >= 512 {
                entries.clear();
            }
            entries.insert(key, paths);
        }
    }
}

fn label(
    f: &mut Frame,
    content: String,
    position: Point,
    size: f32,
    bold: bool,
    color: Color,
    edge: Option<(&Labels, f32)>,
) {
    let text = Text {
        content,
        position,
        color,
        size: Pixels(size),
        font: Font {
            weight: if bold {
                font::Weight::Bold
            } else {
                font::Weight::Normal
            },
            ..Font::with_name("Segoe UI")
        },
        shaping: iced::widget::text::Shaping::Advanced,
        ..Text::default()
    };
    if let Some((labels, right)) = edge {
        labels.draw(f, text, right, None);
    } else {
        f.fill_text(text);
    }
}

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
    fn paint_card(
        &self,
        f: &mut Frame,
        ctx: &PaintCtx<'_>,
        idx: usize,
        coverage: Coverage,
        note: Option<&super::corner::CompactNote>,
        mut links: Option<&mut Vec<super::HoveredLink>>,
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
            super::Preview::Drag { selected } if ghost => {
                (i - self.blocks.len() < selected, selected)
            }
            _ => (ctx.selection.contains(&i), ctx.selection.len()),
        };
        let faded = ghost
            && matches!(
                self.preview_kind,
                super::Preview::Normal | super::Preview::Break(_)
            );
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
                let width = super::corner::text_bounds(self.name(c), f32::INFINITY, 12, true).width;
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
                if !display_desc.is_empty() {
                    let width = r.width - 12.;
                    if width > 0. {
                        let description = Text {
                            content: description_lines(
                                &display_desc,
                                mapped_links.into_iter(),
                                width,
                                self.description_end(c, r.height) - y,
                                |mut area, url, raw| {
                                    area.x += r.x + 7.;
                                    area.y += r.y + y;
                                    f.fill_rectangle(
                                        Point::new(area.x, area.y + 12.),
                                        Size::new(area.width, ctx.pixel),
                                        ink.scale_alpha(0.84),
                                    );
                                    if !ghost {
                                        if let Some(links) = links.as_deref_mut() {
                                            links.push(super::HoveredLink {
                                                card: i,
                                                url: url.clone(),
                                                raw: raw.to_owned(),
                                                area,
                                            });
                                        }
                                    }
                                },
                            ),
                            position: Point::new(r.x + 7., r.y + y),
                            size: Pixels(11.),
                            line_height: iced::widget::text::LineHeight::Absolute(Pixels(14.)),
                            font: Font::with_name("Segoe UI"),
                            shaping: iced::widget::text::Shaping::Advanced,
                            color: ink.scale_alpha(0.84),
                            ..Text::default()
                        };
                        let bottom = r.y + self.description_end(c, r.height);
                        description.draw_with(|path, color| {
                            if path.raw().iter().all(|event| {
                                event.to().y <= bottom && event.to().x <= r.x + r.width - 2.
                            }) {
                                f.fill(&path, color);
                            }
                        });
                    }
                }
            }
        }
        if let Some(note) = note {
            let vector_text = movement.is_none() && !super::corner::has_color_glyph(&note.label);
            note_text =
                super::corner::paint_compact_note(f, note, vector_text, &self.paint_cache.labels)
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

    pub(super) fn paint(
        &self,
        state: &Pointer,
        renderer: &Renderer,
        b: Rectangle,
        dark: bool,
        pointer: Option<Point>,
    ) -> Scene {
        let mut f = Frame::new(renderer, b.size());
        let mut f_used = false;
        let w = (b.width - self.gutter()) / 7.;
        let hour = self.surface(b.size()).height / 24.;
        let y_at = |minute| self.viewport.screen(self.scale.fraction_at(minute)) * b.height;
        let colors = crate::style::colors(dark);
        let line = colors.grid;
        let ink = colors.text;
        // Align the edges in window coordinates. A logical unit can span
        // fractional device pixels, including at the canvas origin.
        let scale = self.display_scale;
        let pixel = 1. / scale;
        let align = |v: f32, origin: f32| ((origin + v) * scale).round() / scale - origin;
        self.bounds.set(Some(b));
        // The gesture owns the highlight until commit or cancellation. Preserve
        // the original selection for group membership and Escape.
        let drag = state
            .drag
            .as_ref()
            .filter(|d| d.started() && d.week == self.week && d.generation == self.generation);
        let marquee = drag
            .filter(|d| d.mode == Mode::Select)
            .map(|d| self.marquee(d, b.size()));
        let (focus, selection) =
            if drag.is_some() || matches!(self.preview_kind, super::Preview::Drag { .. }) {
                (None, marquee.as_deref().unwrap_or_default())
            } else {
                (self.focus, self.selected.as_slice())
            };
        let background = self.paint_cache.draw(self, renderer, b, dark, |f| {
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
        });
        let mut layers = Vec::with_capacity(11);
        layers.push(background);
        let motion = self.motion(b.size());
        let boxes = self.layout.get(self, b.size());
        let live = matches!(self.preview_kind, super::Preview::Drag { .. });
        // Layout lifts the live preview above the stationary cards. Keep
        // stationary paths until their position or icon visibility changes.
        let fixed = if live {
            boxes.partition_point(|(i, _, _)| *i < self.blocks.len())
        } else {
            boxes.len()
        };
        let covered = |idx: usize| {
            let (i, r, day) = boxes[idx];
            if self.icon(self.display_block(i)).is_none() {
                return false;
            }
            let Some(icon) = self
                .viewport
                .visible(r, b.height)
                .and_then(|r| self.icon_rect(r))
            else {
                return false;
            };
            boxes[idx + 1..]
                .iter()
                .filter(|&&(_, _, other_day)| other_day == day)
                .filter_map(|(_, other, _)| self.viewport.visible(*other, b.height))
                .any(|other| icon.intersects(&other))
        };
        let ctx = PaintCtx {
            boxes: &boxes,
            size: b.size(),
            dark,
            colors,
            pixel,
            focus,
            selection,
            motion,
            live,
        };
        // The software renderer damages the full bounds of an invalidated
        // cache. Bound each one to its column, including the outline.
        let day_bounds = |d: usize| Rectangle {
            x: self.gutter() + d as f32 * w - 3.,
            y: 0.,
            width: w,
            height: b.height,
        };
        let stationary_fast =
            !live && self.ghosts.is_empty() && motion.is_none() && self.color_preview.is_none();
        let mut stationary_cache = self.paint_cache.stationary.borrow_mut();
        let stationary_hit = stationary_fast
            && stationary_cache
                .as_ref()
                .is_some_and(|k| k.matches(self, focus, selection, b.size(), dark));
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
                let day_indices: Vec<usize> =
                    (0..fixed).filter(|&idx| boxes[idx].2 == base).collect();
                let entries: Vec<_> = day_indices
                    .iter()
                    .map(|&idx| {
                        let (index, rect, _) = boxes[idx];
                        let block = self.display_block(index);
                        let hide_note = !live && self.corner == Some(super::Corner(index, base));
                        let note = super::corner::canvas_note(self, &boxes, idx, b.size(), live);
                        let overlapping = day_indices
                            .iter()
                            .any(|&other| other != idx && boxes[other].1.intersects(&rect));
                        let key = CardKey {
                            index,
                            rect,
                            coverage: Coverage {
                                icon_covered: covered(idx),
                                overlapping,
                            },
                            elapsed: self.elapsed(block),
                            focus: focus == Some(index) && self.segment.is_none_or(|d| d == base),
                            selected: selection.contains(&index).then_some(selection.len()),
                            hide_note,
                            note_rect: note.as_ref().map(|n| n.compact),
                        };
                        (idx, key, note)
                    })
                    .collect();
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
                            &ctx,
                            *idx,
                            card.coverage,
                            note.as_ref(),
                            Some(&mut links),
                        );
                    }
                };
                if motion.is_some_and(|m| {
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
            *stationary_cache = stationary_fast
                .then(|| StationaryKey::capture(self, focus, selection, b.size(), dark));
        }
        for idx in fixed..boxes.len() {
            f_used = true;
            let (_, r, day) = boxes[idx];
            let overlapping = boxes.iter().enumerate().any(|(j, (_, other, other_day))| {
                j != idx && *other_day == day && r.intersects(other)
            });
            let note = super::corner::canvas_note(self, &boxes, idx, b.size(), live);
            self.paint_card(
                &mut f,
                &ctx,
                idx,
                Coverage {
                    icon_covered: covered(idx),
                    overlapping,
                },
                note.as_ref(),
                None,
            );
        }
        // Tiny-skia paints color glyphs after paths within a layer. Keep the
        // clock in its own renderer layer, above the card and below note controls.
        let mut clock_layer = Vec::new();
        if self.now >= self.week && self.now < self.week + WEEK {
            let x = self.gutter() + w * ((self.now - self.week) / DAY) as f32;
            let y = align(y_at(self.now.rem_euclid(DAY)), b.y);
            let right = align(x + w, b.x);
            let x = align(x, b.x);
            let blue = colors.accent;
            // The time indicator changes once a minute. Do not include it
            // in every mouse repaint, especially when it is on a different day.
            let row = Rectangle::new(Point::new(x - 1., y - 5.), Size::new(right - x + 2., 10.));
            if let Some(visible) = row.intersection(&Rectangle::with_size(b.size())) {
                if f_used {
                    layers.push(f.into_geometry());
                    f = Frame::new(renderer, b.size());
                    f_used = false;
                }
                let clock = |frame: &mut Frame| {
                    if motion.is_some() {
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
                if let Some(m) = motion {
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
        }
        if let Some(slot) = self
            .slot
            .filter(|_| state.drag.is_none() && self.ghosts.is_empty())
        {
            f_used = true;
            let x = self.gutter() + w * ((slot - self.week) / DAY) as f32;
            let y = align(y_at(slot.rem_euclid(DAY)), b.y);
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
                    Size::new((end - left).min(3.), pixel),
                    colors.accent.scale_alpha(0.55),
                );
                left += 6.;
            }
        }
        if state.drag.is_none() && state.ruler.is_none() && self.ghosts.is_empty() {
            if self.blocks.is_empty() && self.slot.is_none() {
                let x = self.gutter() + (b.width - self.gutter() - 234.) / 2.;
                let y = y_at(9 * 60) - 25.;
                if y >= 0. && y + 50. < b.height {
                    f_used = true;
                    let area = Rectangle::new(Point::new(x, y), Size::new(234., 50.));
                    stroke_bounds(&mut f, area);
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
                        &mut f,
                        "Your week is open".into(),
                        Point::new(x + 62., y + 5.),
                        14.,
                        true,
                        ink,
                        None,
                    );
                    label(
                        &mut f,
                        "Drag on a day to schedule an activity.".into(),
                        Point::new(x + 17., y + 26.),
                        12.,
                        false,
                        ink.scale_alpha(0.82),
                        None,
                    );
                }
            }
            let hovered = pointer.and_then(|p| self.hit(b, p));
            if let Some((idx, rect, base)) = hovered {
                let block = &self.blocks[idx];
                let start = block.start;
                if rect.height >= 18. && !(self.selected.len() > 1 && self.selected.contains(&idx))
                {
                    let width = (rect.width * 0.35).min(24.);
                    let x = rect.x + (rect.width - width) * 0.5;
                    // Snap the shared thickness once. At 125% two logical units
                    // straddle 2.5 pixels, so snapping each edge can give unequal bars.
                    // Stay within the card's edge padding, outside its note.
                    let thickness = (2. * scale).floor().max(1.) / scale;
                    let top = ((rect.y + b.y + 3.) * scale).floor() / scale - b.y - thickness;
                    let bottom = ((rect.y + b.y + rect.height - 3.) * scale).ceil() / scale - b.y;
                    for (y, active) in [(top, start >= base), (bottom, block.end <= base + DAY)] {
                        if !active {
                            continue;
                        }
                        let handle = Rectangle::new(Point::new(x, y), Size::new(width, thickness));
                        let above = boxes
                            .iter()
                            .rev()
                            .take_while(|(i, _, day)| (*i, *day) != (idx, base))
                            .filter_map(|(_, other, _)| self.viewport.visible(*other, b.height));
                        let draw = |f: &mut Frame, part: Rectangle| {
                            stroke_bounds(f, part);
                            if let Some(m) = motion.filter(|_| self.active_at_clock(idx, base)) {
                                f.with_save(|f| {
                                    m.apply(f);
                                    f.fill(
                                        &Path::rectangle(part.position(), part.size()),
                                        ink.scale_alpha(0.66),
                                    );
                                });
                            } else {
                                f.fill_rectangle(
                                    part.position(),
                                    part.size(),
                                    ink.scale_alpha(0.66),
                                );
                            }
                        };
                        match super::corner::clip::exposed(handle, above) {
                            None => {
                                f_used = true;
                                draw(&mut f, handle);
                            }
                            Some(parts) => {
                                for part in parts {
                                    f_used = true;
                                    draw(&mut f, part);
                                }
                            }
                        }
                    }
                }
            }
            let time_width = if self.twelve { 50. } else { 28. };
            if let Some(pt) = pointer.filter(|p| {
                p.x >= self.gutter() && p.x + 14. + time_width <= b.width && hovered.is_none()
            }) {
                f_used = true;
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
                label(&mut f, time, pos, 10., false, ink, None);
            }
        }
        if f_used {
            layers.push(f.into_geometry());
        }
        let mut gesture = Vec::new();
        let guide = drag.and_then(|d| {
            if d.mode == Mode::Move {
                return None;
            }
            let tint = colors.accent.scale_alpha(0.30);
            if d.mode == Mode::Select {
                let mut f = Frame::new(renderer, b.size());
                let rect = d.area();
                stroke_bounds(&mut f, rect);
                f.fill_rectangle(rect.position(), rect.size(), tint);
                return Some(f.into_geometry());
            }
            let plan = self.proposal(d, b.size(), state.modifiers)?;
            let (start, end) = match plan {
                super::DropPlan::Create(a, b) | super::DropPlan::Resize(_, a, b) => (a, b),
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
                // Keep 7 fixed slots so backwards multi-day drags never shift indices in
                // damage::list, and fold the duration guide into the active day's cache so
                // tiny-skia only processes one merged damage region and one Geometry group.
                for n in 0..7 {
                    let base = self.week + n * DAY;
                    let layer = &self.paint_cache.days[n as usize];
                    let visible = (start < base + DAY && end > base)
                        .then(|| {
                            let rect =
                                layout::draft_rect(self, self.surface(b.size()), base, start, end);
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
                            dark,
                            guide: guide_minutes,
                        });
                        if layer.draft_key.replace(key) != key {
                            layer.draft.clear();
                        }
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
                        gesture.push(layer.draft.draw_with_bounds(renderer, bounds, |f| {
                            draft(
                                f,
                                r,
                                format!("{} - {}", self.time(from), self.time(until)),
                                dark,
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
                                    &ctx,
                                    false,
                                );
                            }
                        }));
                    } else {
                        if layer.draft_key.replace(None).is_some() {
                            layer.draft.clear();
                        }
                        gesture.push(layer.draft.draw_with_bounds(
                            renderer,
                            Rectangle::default(),
                            |_| {},
                        ));
                    }
                }
                return None;
            }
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
                        &ctx,
                        true,
                    );
                }
            }
            Some(f.into_geometry())
        });
        gesture.extend(guide);
        Scene {
            cards: layers,
            clock: clock_layer,
            gesture,
        }
    }
}

fn draft(f: &mut Frame, r: Rectangle, interval: String, dark: bool, labels: &Labels) {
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

#[test]
fn stripe_follows_both_corners() {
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
