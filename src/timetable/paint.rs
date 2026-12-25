//! Drawing uses the same zoomed day segments as hit testing.
mod cards;
mod grid;
mod links;
mod overlays;

pub(super) use links::paragraph;

use super::{layout, Grid, Mode, Pointer, Preview};
use grid::{DayLayer, StationaryKey, StyleKey};
use iced::widget::canvas::{self, Frame, Geometry, Path, Text};
use iced::{font, Color, Font, Pixels, Point, Rectangle, Renderer, Size};

// The vector text paths are expensive. Keep the stationary layer through hover,
// typing, drag previews and clock ticks. Data edits replace it in Grid::refresh.
#[derive(Default)]
pub(in crate::timetable) struct Background {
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
pub(in crate::timetable) struct Overlay(std::cell::Cell<Vec<Geometry>>);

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

struct PaintCtx<'a> {
    boxes: &'a [(usize, Rectangle, i64)],
    size: Size,
    col_width: f32,
    dark: bool,
    colors: &'static crate::style::Colors,
    pixel: f32,
    focus: Option<usize>,
    selection: &'a [usize],
    motion: Option<super::wiggle::Motion>,
    live: bool,
}

// Tiny-skia computes damage from the path centerline, excluding the outer stroke.
fn stroke_bounds(f: &mut Frame, r: Rectangle) {
    let area = r.expand(2.);
    f.fill_rectangle(area.position(), area.size(), Color::TRANSPARENT);
}

// Rebuilding a day during a drag otherwise shapes every unchanged title and
// time again. Store paths relative to Point::ORIGIN and translate on draw.
#[derive(Default)]
pub(in crate::timetable) struct Labels(
    std::cell::RefCell<std::collections::HashMap<LabelKey, Vec<Path>>>,
);

#[derive(Hash, Eq, PartialEq)]
struct LabelKey {
    content: String,
    size_bits: u32,
    bold: bool,
    line_height_abs: bool,
    line_height_bits: u32,
}

impl Labels {
    pub(in crate::timetable) fn draw(
        &self,
        f: &mut Frame,
        text: Text,
        right: f32,
        bottom: Option<f32>,
    ) {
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

impl Grid {
    pub(super) fn paint(
        &self,
        state: &Pointer,
        renderer: &Renderer,
        b: Rectangle,
        dark: bool,
        pointer: Option<Point>,
    ) -> Scene {
        let w = (b.width - self.gutter()) / 7.;
        let hour = self.surface(b.size()).height / 24.;
        let colors = crate::style::colors(dark);
        let pixel = 1. / self.display_scale;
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
            if drag.is_some() || matches!(self.preview_kind, Preview::Drag { .. }) {
                (None, marquee.as_deref().unwrap_or_default())
            } else {
                (self.focus, self.selected.as_slice())
            };

        let mut layers = Vec::with_capacity(11);
        layers.push(self.paint_grid_background(renderer, b, dark, colors, w, hour));

        let motion = self.motion(b.size());
        let boxes = self.layout.get(self, b.size());
        let live = matches!(self.preview_kind, Preview::Drag { .. });
        // Layout lifts the live preview above the stationary cards. Keep
        // stationary paths until their position or icon visibility changes.
        let fixed = if live {
            boxes.partition_point(|(i, _, _)| *i < self.blocks.len())
        } else {
            boxes.len()
        };
        let ctx = PaintCtx {
            boxes: &boxes,
            size: b.size(),
            col_width: w,
            dark,
            colors,
            pixel,
            focus,
            selection,
            motion,
            live,
        };

        self.paint_day_layers(renderer, b, &ctx, fixed, &mut layers);
        let clock_layer = self.paint_clock(renderer, b, &ctx);
        self.paint_slot_and_hover(renderer, b, &ctx, state, pointer, &mut layers);
        let gesture = self.paint_drag_overlays(renderer, b, &ctx, drag, state.modifiers);

        Scene {
            cards: layers,
            clock: clock_layer,
            gesture,
        }
    }
}
