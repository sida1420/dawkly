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
    labels: Labels,
    pub(super) gesture: Gesture,
    key: std::cell::RefCell<Option<StyleKey>>,
}
// The input canvas owns the pointer. Its final, transient geometry is
// consumed in the same draw pass after the card widgets, below app popups.
#[derive(Default)]
pub(super) struct Gesture(std::cell::Cell<Vec<Geometry>>);

impl canvas::Program<crate::Message> for Gesture {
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
    gesture: Vec<Geometry>,
}

impl Scene {
    pub(super) fn split(self, foreground: &Gesture) -> Vec<Geometry> {
        foreground.0.set(self.gesture);
        self.cards
    }
}
#[cfg(test)]
impl IntoIterator for Scene {
    type Item = Geometry;
    type IntoIter = std::vec::IntoIter<Geometry>;
    fn into_iter(mut self) -> Self::IntoIter {
        self.cards.extend(self.gesture);
        self.cards.into_iter()
    }
}
#[derive(Default)]
struct DayLayer {
    draft: canvas::Cache,
    interval: std::cell::Cell<Option<(i64, i64, bool)>>,
    cards: std::cell::RefCell<Vec<CardKey>>,
    links: std::cell::RefCell<Vec<LinkHit>>,
    geometry: canvas::Cache,
}
#[derive(Clone, Copy, PartialEq)]
struct CardKey {
    index: usize,
    rect: Rectangle,
    covered: bool,
    overlapping: bool,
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
struct LinkHit {
    card: usize,
    area: Rectangle,
    url: url::Url,
}
impl Background {
    pub(super) fn link_at(&self, card: usize, at: Point) -> Option<url::Url> {
        self.days.iter().find_map(|day| {
            day.links
                .borrow()
                .iter()
                .find(|h| h.card == card && h.area.contains(at))
                .map(|h| h.url.clone())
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
                day.draft.clear();
            }
        }
        self.geometry.draw(renderer, bounds.size(), paint)
    }
}
// Canvas text defaults to word-only wrapping. Materialize the visible lines
// from the same paragraph engine so URLs and long words wrap too.
fn description_lines(
    content: &str,
    width: f32,
    height: f32,
    mut hit: impl FnMut(Rectangle, &url::Url),
) -> String {
    use iced_core::text::{Paragraph as _, Wrapping};
    let paragraph = iced_graphics::text::Paragraph::with_text(iced_core::text::Text {
        content,
        bounds: Size::new(width, height),
        size: Pixels(11.),
        line_height: iced_core::text::LineHeight::Absolute(Pixels(14.)),
        font: Font::with_name("Segoe UI"),
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: iced_core::text::Shaping::Advanced,
        wrapping: Wrapping::WordOrGlyph,
    });
    let links: Vec<_> = crate::platform::links::ranges(content).collect();
    let mut offsets = vec![0];
    if !links.is_empty() {
        offsets.extend(content.match_indices('\n').map(|(i, _)| i + 1));
    }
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
        for (range, url) in &links {
            let Some(&offset) = offsets.get(run.line_i) else {
                continue;
            };
            if range.start >= offset + end || range.end <= offset + start {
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
                );
            }
        }
    }
    result
}

#[test]
fn long_description_wraps_inside_the_available_rows() {
    let word = "e".repeat(70);
    let lines = description_lines(&word, 80., 140., |_, _| {});
    assert!(lines.lines().count() > 1);
    assert_eq!(lines.replace('\n', ""), word);
    assert_eq!(
        description_lines(&word, 80., 28., |_, _| {})
            .lines()
            .count(),
        2
    );
    assert_eq!(
        description_lines("one\ntwo", 80., 28., |_, _| {}),
        "one\ntwo"
    );
}

// Tiny-skia computes damage from the path centerline, excluding the outer stroke.
fn stroke_bounds(f: &mut Frame, r: Rectangle) {
    let area = r.expand(2.);
    f.fill_rectangle(area.position(), area.size(), Color::TRANSPARENT);
}

// Rebuilding a day during a drag otherwise shapes every unchanged title and
// time again. Keep only short labels, with a hard bound for raster emoji.
#[derive(Default)]
struct Labels(std::cell::RefCell<std::collections::VecDeque<LabelEntry>>);
type LabelEntry = (Text, Vec<(Path, Color)>);

impl Labels {
    fn draw(&self, f: &mut Frame, text: Text, right: f32) {
        let mut entries = self.0.borrow_mut();
        let mut paint = |path: &Path, color| {
            if path.raw().iter().all(|event| event.to().x <= right) {
                f.fill(path, color);
            }
        };
        if let Some((_, paths)) = entries.iter().find(|(t, _)| {
            t.position == text.position
                && t.size == text.size
                && t.font == text.font
                && t.color == text.color
                && t.content == text.content
        }) {
            for (path, color) in paths {
                paint(path, *color);
            }
            return;
        }
        let mut paths = Vec::new();
        text.draw_with(|path, color| {
            paint(&path, color);
            if paths.len() <= 64 {
                paths.push((path, color));
            }
        });
        if paths.len() <= 64 && text.content.len() <= 256 {
            if entries.len() == 96 {
                entries.pop_front();
            }
            entries.push_back((text, paths));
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
        labels.draw(f, text, right);
    } else {
        f.fill_text(text);
    }
}

// The inset accent follows the same two left corners as the card. The
// inner curve is shifted by the stripe width, like Tauri's inset shadow.
fn accent_path(r: Rectangle, radius: f32) -> Path {
    let x = r.x;
    let y = r.y;
    let bottom = y + r.height;
    let width = 3_f32.min((r.width - radius).max(0.));
    if radius <= 0.01 {
        return Path::rectangle(Point::new(x, y), Size::new(width.max(3_f32.min(r.width)), r.height));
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
    pub(super) fn paint(
        &self,
        state: &Pointer,
        renderer: &Renderer,
        b: Rectangle,
        dark: bool,
        pointer: Option<Point>,
    ) -> Scene {
        let mut f = Frame::new(renderer, b.size());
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
                f.fill(
                    &Path::rounded_rectangle(
                        Point::new(left, 0.),
                        Size::new(right - left, b.height),
                        iced::border::Radius::default().bottom_right(corner),
                    ),
                    colors.day_surface(weekend),
                );
                f.fill_rectangle(
                    Point::new(left - pixel, 0.),
                    Size::new(pixel, b.height),
                    if d == 0 { colors.line } else { line },
                );
            }
            for h in (0..=24).step_by(if hour >= 28. { 1 } else { 2 }) {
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
                f.fill_text(Text {
                    content: self.time(h * 60),
                    position: Point::new(self.gutter() - 10., (y - 5.).clamp(0., b.height - 14.)),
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
            let (i, r, _) = boxes[idx];
            if self.icon(self.display_block(i)).is_none() {
                return false;
            }
            let Some(r) = self.viewport.visible(r, b.height) else {
                return false;
            };
            if r.height < 12. {
                return false;
            }
            let y = 6. + layout::offsets(r.height as f64, self.times).0 as f32;
            let icon = Rectangle::new(Point::new(r.x + 7., r.y + y), Size::new(15., 14.));
            boxes[idx + 1..]
                .iter()
                .filter_map(|(_, other, _)| self.viewport.visible(*other, b.height))
                .any(|other| icon.intersects(&other))
        };
        let overlapping = |idx: usize| {
            let (_, r, day) = boxes[idx];
            boxes.iter().enumerate().any(|(j, (_, other, other_day))| {
                j != idx && *other_day == day && r.intersects(other)
            })
        };
        let paint_card = |f: &mut Frame,
                          idx: usize,
                          icon_covered: bool,
                          is_overlapping: bool,
                          links: &mut Vec<LinkHit>| {
            let (i, r, base) = boxes[idx];
            let Some(r) = self.viewport.visible(r, b.height) else {
                return;
            };
            if r.width <= 0. || r.height <= 0. {
                return;
            }
            let c = self.display_block(i);
            let ghost = i >= self.blocks.len();
            let unassigned = ghost && c.id.is_empty() && c.standalone();
            if unassigned && self.name(c).is_empty() {
                draft(f, r, self.interval(c, base), dark, &self.paint_cache.labels);
                return;
            }
            let movement = motion.filter(|_| self.active_at_clock(i, base));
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
            let tint = if dark { 0.245 } else { 0.15 };
            let ink = if dark { ink } else { mix(ink, 0.2) };
            let radius = (r.height / 3.).min(5.).min(r.width * 0.5);
            let rect = Path::rounded_rectangle(r.position(), r.size(), radius.into());
            let (selected, count) = match self.preview_kind {
                super::Preview::Drag { selected } if ghost => {
                    (i - self.blocks.len() < selected, selected)
                }
                _ => (selection.contains(&i), selection.len()),
            };
            let faded = ghost
                && matches!(
                    self.preview_kind,
                    super::Preview::Normal | super::Preview::Break(_)
                );
            let moving = ghost && matches!(self.preview_kind, super::Preview::Drag { .. });
            // A selected card is the reference, even in the middle of a stack.
            // Live drag previews retain their separate see-through treatment.
            let dim = if moving && selected {
                boxes[..idx]
                    .iter()
                    .any(|(_, other, _)| boxes[idx].1.intersects(other))
            } else {
                !ghost
                    && !selected
                    && focus != Some(i)
                    && (!selection.is_empty() || focus.is_some())
                    && boxes[..idx].iter().any(|(j, other, _)| {
                        (selection.contains(j) || focus == Some(*j))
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
            let past = !ghost && !selected && focus != Some(i) && self.elapsed(c);
            let body = mix(colors.timetable, if past { tint * 0.55 } else { tint });
            let strength = if past { 0.76 } else { 1. };
            let icon_ink = ink.scale_alpha(opacity);
            let ink = icon_ink.scale_alpha(strength);
            let accent = accent.scale_alpha(opacity * strength);
            let outline_overlap = is_overlapping && !unassigned && !(ghost && !moving);
            if ghost || selected || focus == Some(i) || outline_overlap {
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
                focus == Some(i) && !selected && self.segment.is_none_or(|d| d == base);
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
            if r.height >= 12. {
                {
                    let frame = &mut *f;
                    let right = Some((&self.paint_cache.labels, r.x + r.width - 2.));
                    let (title, _) = layout::offsets(r.height as f64, self.times);
                    let pad = 4. + title as f32;
                    let (icon, repeat, _) = self.heading(c, r.width);
                    let mut x = r.x + 7.;
                    if let Some(key) = icon {
                        // Iced composites color glyphs after paths. Suppress an icon
                        // behind a higher card instead of drawing through that card.
                        // Color emoji use a higher baseline than the Segoe UI title paths.
                        let icon_y = pad + 2.;
                        let pos = Point::new(x, r.y + icon_y);
                        if pos.y >= 0.
                            && pos.y + 14. <= b.height.min(r.y + r.height)
                            && !icon_covered
                        {
                            icon_text = Some((
                                Point::new(pos.x + 7., pos.y + 7.),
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
                        frame,
                        format!("{}{}", self.name(c), if repeat { " ↻" } else { "" }),
                        Point::new(x, r.y + pad),
                        12.,
                        true,
                        ink,
                        right,
                    );
                    if let Some(y) = self.time_row(r.height) {
                        label(
                            frame,
                            self.interval(c, base),
                            Point::new(r.x + 7., r.y + y),
                            10.,
                            false,
                            colors.secondary.scale_alpha(opacity * strength),
                            right,
                        );
                    }
                    if let Some(y) = self.description_row(c, r.height) {
                        if let Some(s) = &c.profile.description {
                            let width = r.width - 12.;
                            if width > 0. {
                                let description = Text {
                                    content: description_lines(
                                        s,
                                        width,
                                        self.description_end(c, r.height) - y,
                                        |mut area, url| {
                                            area.x += r.x + 7.;
                                            area.y += r.y + y;
                                            frame.fill_rectangle(
                                                Point::new(area.x, area.y + 12.),
                                                Size::new(area.width, pixel),
                                                ink.scale_alpha(0.84),
                                            );
                                            if !ghost {
                                                links.push(LinkHit {
                                                    card: i,
                                                    area,
                                                    url: url.clone(),
                                                });
                                            }
                                        },
                                    ),
                                    position: Point::new(r.x + 7., r.y + y),
                                    size: Pixels(11.),
                                    line_height: iced::widget::text::LineHeight::Absolute(Pixels(
                                        14.,
                                    )),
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
                                        frame.fill(&path, color);
                                    }
                                });
                            }
                        }
                    }
                }
            }
            if !unassigned
                && (!ghost || live)
                && (live || self.corner != Some(super::Corner(i, base)))
                && !self.note(c).is_empty()
            {
                if let Some(note) = super::corner::compact_note(self, &boxes, idx, b.size(), false)
                {
                    if !super::corner::note_needs_overlay(self, &boxes, idx, b.size(), &note, live) {
                        let vector_text =
                            movement.is_none() && !super::corner::has_color_glyph(&note.label);
                        note_text = super::corner::paint_compact_note(f, &note, vector_text)
                            .map(|text| (note.compact.center(), text));
                    }
                }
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
        };
        // The software renderer damages the full bounds of an invalidated
        // cache. Bound each one to its column, including the outline.
        for (d, day) in self.paint_cache.days.iter().enumerate() {
            let base = self.week + d as i64 * DAY;
            let indices = (0..fixed).filter(|&idx| boxes[idx].2 == base);
            let mut cards = day.cards.borrow_mut();
            let keys = indices.clone().map(|idx| {
                let (index, rect, _) = boxes[idx];
                let block = self.display_block(index);
                let has_note = (index < self.blocks.len() || live) && !self.note(block).is_empty();
                let hide_note = !live && self.corner == Some(super::Corner(index, base));
                let note_rect = (!hide_note && has_note)
                    .then(|| {
                        super::corner::compact_note(self, &boxes, idx, b.size(), false)
                            .filter(|n| {
                                !super::corner::note_needs_overlay(self, &boxes, idx, b.size(), n, live)
                            })
                            .map(|n| n.compact)
                    })
                    .flatten();
                CardKey {
                    index,
                    rect,
                    covered: covered(idx),
                    overlapping: overlapping(idx),
                    elapsed: self.elapsed(block),
                    focus: focus == Some(index) && self.segment.is_none_or(|d| d == base),
                    selected: selection.contains(&index).then_some(selection.len()),
                    hide_note,
                    note_rect,
                }
            });
            if !cards.iter().copied().eq(keys.clone()) {
                day.geometry.clear();
                cards.clear();
                cards.extend(keys);
            }
            // Put both clip edges inside the gap between cards, away from
            // the antialiased accents and selection outlines.
            let bounds = Rectangle {
                x: self.gutter() + d as f32 * w - 3.,
                y: 0.,
                width: w,
                height: b.height,
            };
            if motion.is_some_and(|m| {
                m.day == base && cards.iter().any(|c| self.active_at_clock(c.index, base))
            }) {
                // Rotated corners can cross the day cache's clip. Keep the stationary cache intact.
                let mut frame = Frame::new(renderer, b.size());
                let mut links = day.links.borrow_mut();
                links.clear();
                for (idx, card) in indices.zip(cards.iter()) {
                    paint_card(&mut frame, idx, card.covered, card.overlapping, &mut links);
                }
                layers.push(frame.into_geometry());
                continue;
            }
            layers.push(day.geometry.draw_with_bounds(renderer, bounds, |f| {
                let mut links = day.links.borrow_mut();
                links.clear();
                for (idx, card) in indices.zip(cards.iter()) {
                    paint_card(f, idx, card.covered, card.overlapping, &mut links);
                }
            }));
        }
        for idx in fixed..boxes.len() {
            paint_card(&mut f, idx, covered(idx), overlapping(idx), &mut Vec::new());
        }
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
                layers.push(f.into_geometry());
                f = Frame::new(renderer, b.size());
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
                    f.with_save(|frame| {
                        m.apply(frame);
                        stroke_bounds(frame, row);
                        clock(frame);
                    });
                } else {
                    layers.push(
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
                    let area = Rectangle::new(Point::new(x, y), Size::new(234., 50.));
                    stroke_bounds(&mut f, area);
                    let plate =
                        Path::rounded_rectangle(area.position(), area.size(), 7.into());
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
                            None => draw(&mut f, handle),
                            Some(parts) => {
                                for part in parts {
                                    draw(&mut f, part)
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
        layers.push(f.into_geometry());
        let mut gesture = Vec::new();
        let guide = drag.and_then(|d| {
            if d.mode == Mode::Move {
                return None;
            }
            let mut f = Frame::new(renderer, b.size());
            let tint = colors.accent.scale_alpha(0.30);
            if d.mode == Mode::Select {
                let rect = d.area();
                stroke_bounds(&mut f, rect);
                f.fill_rectangle(rect.position(), rect.size(), tint);
            } else {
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
                for n in 0..7 {
                    let base = self.week + n * DAY;
                    if start >= base + DAY || end <= base {
                        continue;
                    }
                    let rect = layout::draft_rect(self, self.surface(b.size()), base, start, end);
                    let Some(r) = self.viewport.visible(rect, b.height) else {
                        continue;
                    };
                    let top = r.y.max(0.);
                    let bottom = (r.y + r.height).min(b.height);
                    if d.mode == Mode::Create {
                        // Keep each segment separate so changing the endpoint only
                        // damages its column, even on a backwards drag.
                        let layer = &self.paint_cache.days[n as usize];
                        let from = (start - base).max(0);
                        let until = (end - base).min(DAY);
                        let key = Some((from, until, self.twelve));
                        if layer.interval.replace(key) != key {
                            layer.draft.clear();
                        }
                        gesture.push(layer.draft.draw_with_bounds(renderer, r.expand(2.), |f| {
                            draft(
                                f,
                                r,
                                format!("{} - {}", self.time(from), self.time(until)),
                                dark,
                                &self.paint_cache.labels,
                            );
                        }));
                    }
                    if base == day {
                        duration_guide(
                            &mut f,
                            (r.x + r.width + 2.).min(b.width - 2.),
                            top..bottom,
                            end - start,
                            &self.paint_cache.labels,
                            dark,
                            ink,
                        );
                    }
                }
            }
            Some(f.into_geometry())
        });
        gesture.extend(guide);
        Scene {
            cards: layers,
            gesture,
        }
    }
}

fn draft(f: &mut Frame, r: Rectangle, interval: String, dark: bool, labels: &Labels) {
    let colors = crate::style::colors(dark);
    let radius = (r.height / 4.).min(6.).min(r.width * 0.5);
    let path = Path::rounded_rectangle(r.position(), r.size(), radius.into());
    stroke_bounds(f, r);
    f.fill(&path, colors.soft.scale_alpha(0.45));
    let mut border = canvas::Stroke::default().with_color(colors.accent);
    border.line_dash.segments = &[3., 2.];
    f.stroke(&path, border);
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
    dark: bool,
    ink: Color,
) {
    let colors = crate::style::colors(dark);
    let accent = colors.accent;
    let (top, bottom) = (span.start, span.end);
    f.fill_rectangle(
        Point::new(right - 5., top - 2.),
        Size::new(11., (bottom - top).max(0.) + 4.),
        Color::TRANSPARENT,
    );
    f.fill_rectangle(Point::new(right, top), Size::new(1., bottom - top), accent);
    for y in [top, (bottom - 1.).max(top)] {
        f.fill_rectangle(Point::new(right - 3., y), Size::new(7., 1.), accent);
    }
    let duration = crate::editor::duration(minutes);
    let width = duration.len() as f32 * 6.5 + 12.;
    let y = if top >= 23. {
        top - 23.
    } else if bottom + 23. < f.height() {
        bottom + 2.
    } else {
        // A full-height segment leaves no outside margin. Keep the range
        // on the first line and the total below it.
        top + 23.
    };
    let pos = Point::new((right - width).max(1.), y);
    let rect = Path::rounded_rectangle(pos, Size::new(width, 21.), 5.into());
    // Enclose the antialiased border in the dirty region as the guide moves.
    f.fill_rectangle(
        Point::new(pos.x - 2., pos.y - 2.),
        Size::new(width + 4., 25.),
        Color::TRANSPARENT,
    );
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
        ink,
        // Keep glyph damage local instead of invalidating an unbounded text layer.
        Some((labels, f.width())),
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
