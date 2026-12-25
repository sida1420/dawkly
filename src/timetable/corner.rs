//! Card controls live above the canvas. Hover and edit use the same anchor.
//!
//! Canonical timetable render order (bottom to top):
//! 1. Grid background (columns, hour lines, gutter labels) — `base_canvas`
//! 2. Cards, activity icons, stationary compact notes (ordered by `boxes`) — `base_canvas`
//! 3. Slot indicator, empty-week hint, hover resize handles, pointer hover time — `base_canvas`
//! 4. Reaction emojis & overlay compact notes (clipped behind foreground/dragged cards) — `surface`
//! 5. Current-time line (`clock_layer`, mouse-transparent) — `surface`
//! 6. Expanded note backdrop (when editing `Panel::Note`) — `surface`
//! 7. Expanded note bubble + tail (`top`) — `surface`
//! 8. Hover countdown tooltip (`hint`) — `surface`
//! 9. Active drag/resize/marquee overlays (`gesture`, mouse-transparent) — `timetable`
//! 10. App-level modals, context menus, and sub-pickers — `view.rs`
pub(super) mod clip;
mod notes;
mod reactions;
mod tooltip;

pub(in crate::timetable) use notes::{
    canvas_note, compact_note, has_color_glyph, paint_compact_note,
};

use crate::{App, Message, Panel};
use iced::{
    widget::{canvas, mouse_area, space, stack},
    Color, Element, Length, Rectangle, Size,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner(pub usize, pub i64);

const TAIL: f32 = 2.; // portion below the bubble body
const NOTE_SIZE: u32 = 12;
const LINE: iced_core::text::LineHeight = iced_core::text::LineHeight::Absolute(iced::Pixels(14.));
const NOTE_INSET: f32 = 7.;

pub(in crate::timetable) fn text_bounds(content: &str, width: f32, size: u32, bold: bool) -> Size {
    use iced_core::text::Paragraph as _;
    super::paint::paragraph(
        content,
        Size::new(width, f32::INFINITY),
        size as f32,
        LINE,
        bold,
    )
    .min_bounds()
}

struct CachedNote {
    limit: f32,
    lines: usize,
    value: (String, Size),
}

#[derive(Default)]
pub(in crate::timetable) struct Previews(
    std::cell::RefCell<std::collections::HashMap<usize, CachedNote>>,
);

impl Previews {
    pub(super) fn clear_ghosts(&mut self, first: usize) {
        self.0.get_mut().retain(|index, _| *index < first);
    }

    fn get(&self, index: usize, note: &str, limit: f32, lines: usize) -> (String, Size) {
        let mut entries = self.0.borrow_mut();
        if let Some(entry) = entries.get(&index) {
            if entry.limit.to_bits() == limit.to_bits() && entry.lines == lines {
                return entry.value.clone();
            }
        }
        let value = notes::preview(note, limit, lines);
        entries.insert(
            index,
            CachedNote {
                limit,
                lines,
                value: value.clone(),
            },
        );
        value
    }
}

pub(in crate::timetable) struct CompactNote {
    pub(in crate::timetable) r: Rectangle,
    pub(in crate::timetable) compact: Rectangle,
    pub(in crate::timetable) label: String,
    pub(super) tint: Color,
    pub(super) free: f32,
    pub(super) shared: bool,
    pub(super) has_icon: bool,
    pub(super) repeat: bool,
}

fn visible_above<'a>(
    grid: &'a super::Grid,
    boxes: &'a [(usize, Rectangle, i64)],
    n: usize,
    area: Rectangle,
    height: f32,
) -> impl Iterator<Item = Rectangle> + 'a {
    boxes[n + 1..]
        .iter()
        .filter(move |&&(_, other, _)| {
            other.x < area.x + area.width && other.x + other.width > area.x
        })
        .filter_map(move |(_, other, _)| grid.viewport.visible(*other, height))
}

impl super::Grid {
    fn base_canvas(&self) -> Element<'_, Message> {
        // Tiny-skia clips paths to canvas bounds but draws color text in its
        // parent layer. Stack overlays get a real renderer layer with this clip.
        stack![
            space().width(Length::Fill).height(Length::Fill),
            canvas(self).width(Length::Fill).height(Length::Fill),
        ]
        .clip(true)
        .into()
    }

    fn clock_layer(&self) -> Element<'_, Message> {
        stack![
            space().width(Length::Fill).height(Length::Fill),
            canvas(&self.paint_cache.clock_overlay)
                .width(Length::Fill)
                .height(Length::Fill)
        ]
        .clip(true)
        .into()
    }

    #[cfg(test)]
    pub(super) fn clipped_canvas(&self) -> Element<'_, Message> {
        stack![self.base_canvas(), self.clock_layer()].into()
    }
}

impl App {
    pub fn timetable(&self, size: Size) -> Element<'_, Message> {
        stack![
            self.surface(size),
            canvas(&self.grid.paint_cache.gesture)
                .width(Length::Fill)
                .height(Length::Fill)
        ]
        .into()
    }

    pub fn surface(&self, size: Size) -> Element<'_, Message> {
        let grid = &self.grid;
        let motion = grid.motion(size);
        let mut layers = stack![grid.base_canvas()];
        let editing = self.editor.as_ref().filter(|e| e.panel == Panel::Note);
        let dragging = matches!(grid.preview_kind, super::Preview::Drag { .. });
        let mut hits = grid.note_hits.borrow_mut();
        hits.clear();
        let mut top = None;
        let mut hint = None;
        let boxes = grid.layout.get(grid, size);
        let mut ctx = SurfaceOverlayCtx {
            size,
            motion,
            editing,
            dragging,
            boxes: &boxes,
            hits: &mut hits,
            top: &mut top,
            hint: &mut hint,
        };
        for (n, &(index, rect, day)) in boxes.iter().enumerate() {
            layers = self.push_surface_card_overlays(n, index, rect, day, &mut ctx, layers);
        }
        layers = layers.push(grid.clock_layer());
        if editing.is_some() {
            layers = layers.push(
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Save)
                    .on_right_press(Message::Save),
            );
        }
        if let Some(expanded) = top {
            hits.push((expanded.key, expanded.anchor));
            layers = layers.push(expanded.item).push(expanded.tail);
        }
        if let Some(hint) = hint {
            layers = layers.push(hint);
        }
        layers.into()
    }

    fn push_surface_card_overlays<'a>(
        &'a self,
        n: usize,
        index: usize,
        rect: Rectangle,
        day: i64,
        ctx: &mut SurfaceOverlayCtx<'a, '_>,
        mut layers: iced::widget::Stack<'a, Message>,
    ) -> iced::widget::Stack<'a, Message> {
        let grid = &self.grid;
        let preview = index >= grid.blocks.len();
        if preview && !ctx.dragging {
            return layers;
        }
        let key = Corner(index, day);
        let active = !ctx.dragging && grid.corner == Some(key);
        let is_edit = ctx.editing.is_some() && active;
        let block = grid.display_block(index);
        let movement = ctx.motion.filter(|_| grid.active_at_clock(index, day));
        let hot = !ctx.dragging && grid.hot == Some(key) && movement.is_none();
        if ctx.hint.is_none()
            && hot
            && self.editor.is_none()
            && grid.corner.is_none()
            && grid.ghosts.is_empty()
            && grid.next_today(block.start)
        {
            *ctx.hint = tooltip::next_block_hint(grid, ctx.boxes, rect, block.start, ctx.size);
        }
        let note = grid.note(block);
        let reaction = grid.reaction(block);
        if !active && !hot && note.is_empty() && reaction.is_none() {
            return layers;
        }
        if ctx.dragging
            && reaction.is_none()
            && (note.is_empty() || (grid.icon(block).is_none() && !has_color_glyph(note)))
        {
            return layers;
        }
        let cn = compact_note(grid, ctx.boxes, n, ctx.size, is_edit);
        let note_state = cn
            .as_ref()
            .map(|cn| note_overlay_state(grid, cn, note, ctx, hot, active));
        if let Some(emoji) = reaction {
            let geom = cn
                .as_ref()
                .map(|cn| (cn.r, cn.has_icon, cn.repeat))
                .or_else(|| {
                    let r = grid.viewport.visible(rect, ctx.size.height)?;
                    let (icon, repeat, _) = grid.heading(block, rect.width);
                    Some((r, icon.is_some(), repeat))
                });
            if let Some((r, has_icon, repeat)) = geom {
                let (show_note, expanded, shared_anchor) = match (&cn, &note_state) {
                    (Some(cn), Some((show, expanded, _, anchor))) => {
                        (*show, *expanded, cn.shared.then_some(*anchor))
                    }
                    _ => (false, false, None),
                };
                layers = reactions::push_reaction_layer(
                    grid,
                    reactions::ReactionLayerArgs {
                        boxes: ctx.boxes,
                        n,
                        size: ctx.size,
                        rect,
                        r,
                        day,
                        key,
                        block,
                        has_icon,
                        repeat,
                        shared_anchor,
                        show_note,
                        expanded,
                        dragging: ctx.dragging,
                        movement,
                        emoji,
                    },
                    layers,
                );
            }
        }
        let (Some(cn), Some((true, expanded, label, anchor))) = (cn, note_state) else {
            return layers;
        };
        notes::push_note_layer(
            grid,
            notes::NoteLayerArgs {
                boxes: ctx.boxes,
                n,
                size: ctx.size,
                key,
                cn: &cn,
                note,
                expanded,
                label,
                anchor,
                editing: ctx.editing,
                active,
                dragging: ctx.dragging,
            },
            ctx.hits,
            layers,
            ctx.top,
        )
    }
}

struct SurfaceOverlayCtx<'a, 'b> {
    size: Size,
    motion: Option<super::wiggle::Motion>,
    editing: Option<&'a crate::editor::Editor>,
    dragging: bool,
    boxes: &'b [(usize, Rectangle, i64)],
    hits: &'b mut Vec<(Corner, Rectangle)>,
    top: &'b mut Option<notes::ExpandedOverlay<'a>>,
    hint: &'b mut Option<iced::widget::Pin<'a, Message>>,
}

fn note_overlay_state(
    grid: &super::Grid,
    cn: &CompactNote,
    note: &str,
    ctx: &SurfaceOverlayCtx<'_, '_>,
    hot: bool,
    active: bool,
) -> (bool, bool, String, Rectangle) {
    let is_edit = ctx.editing.is_some() && active;
    let show = is_edit || (grid.notes && (hot || active || !note.is_empty()) && cn.r.width >= 19.);
    let expanded = is_edit || (active && !note.is_empty());
    let (label, Size { width, height }) = if expanded {
        let draft = if let Some(editor) = ctx.editing.filter(|_| is_edit) {
            editor.note.text()
        } else {
            crate::platform::links::display(note).0
        };
        let note_size = notes::expanded_size(&draft, is_edit);
        (draft, note_size)
    } else {
        (cn.label.clone(), cn.compact.size())
    };
    let anchor = notes::place(cn.r, cn.free, width, height, ctx.size);
    (show, expanded, label, anchor)
}
