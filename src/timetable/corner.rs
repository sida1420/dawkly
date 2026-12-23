//! Card controls live above the canvas. Hover and edit use the same anchor.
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
            if entry.limit == limit && entry.lines == lines {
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
    pub(super) fn clipped_canvas(&self) -> Element<'_, Message> {
        // Tiny-skia clips paths to canvas bounds but draws color text in its
        // parent layer. Stack overlays get a real renderer layer with this clip.
        stack![
            space().width(Length::Fill).height(Length::Fill),
            canvas(self).width(Length::Fill).height(Length::Fill),
            canvas(&self.paint_cache.clock_overlay)
                .width(Length::Fill)
                .height(Length::Fill)
        ]
        .clip(true)
        .into()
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
        let mut layers = stack![grid.clipped_canvas()];
        let editing = self.editor.as_ref().filter(|e| e.panel == Panel::Note);
        let dragging = matches!(grid.preview_kind, super::Preview::Drag { .. });
        let mut hits = grid.note_hits.borrow_mut();
        hits.clear();
        let mut top = None;
        let mut hint = None;
        if self.editor.is_none() && grid.corner.is_none() && grid.ghosts.is_empty() {
            if let Some(link) = &grid.hovered_link {
                hint = Some(tooltip::link_tooltip(link, size));
            }
        }
        let boxes = grid.layout.get(grid, size);
        for (n, &(index, rect, day)) in boxes.iter().enumerate() {
            let preview = index >= grid.blocks.len();
            if preview && !dragging {
                continue;
            }
            let key = Corner(index, day);
            let active = !dragging && grid.corner == Some(key);
            let is_edit = editing.is_some() && active;
            let block = grid.display_block(index);
            let movement = motion.filter(|_| grid.active_at_clock(index, day));
            let hot = !dragging && grid.hot == Some(key) && movement.is_none();
            if hint.is_none()
                && hot
                && self.editor.is_none()
                && grid.corner.is_none()
                && grid.ghosts.is_empty()
                && grid.next_today(block.start)
            {
                hint = tooltip::next_block_hint(grid, &boxes, rect, block.start, size);
            }
            let note = grid.note(block);
            let reaction = grid.reaction(block);
            if !active && !hot && note.is_empty() && reaction.is_none() {
                continue;
            }
            if dragging
                && reaction.is_none()
                && (note.is_empty() || (grid.icon(block).is_none() && !has_color_glyph(note)))
            {
                continue;
            }
            let Some(cn) = compact_note(grid, &boxes, n, size, is_edit) else {
                continue;
            };
            let show_note =
                is_edit || (grid.notes && (hot || active || !note.is_empty()) && cn.r.width >= 19.);
            let expanded = is_edit || (active && !note.is_empty());
            let (label, Size { width, height }) = if expanded {
                let draft = if is_edit {
                    editing.unwrap().note.text()
                } else if grid.compact_links {
                    crate::editor::compact_link_text(note)
                } else {
                    note.to_owned()
                };
                let size = notes::expanded_size(&draft, is_edit);
                (draft, size)
            } else {
                (cn.label.clone(), cn.compact.size())
            };
            let anchor = notes::place(cn.r, cn.free, width, height, size);
            if let Some(emoji) = reaction {
                layers = reactions::push_reaction_layer(
                    grid,
                    reactions::ReactionLayerArgs {
                        boxes: &boxes,
                        n,
                        size,
                        rect,
                        day,
                        key,
                        block,
                        cn: &cn,
                        anchor,
                        show_note,
                        expanded,
                        dragging,
                        movement,
                        emoji,
                    },
                    layers,
                );
            }
            if !show_note {
                continue;
            }
            layers = notes::push_note_layer(
                grid,
                notes::NoteLayerArgs {
                    boxes: &boxes,
                    n,
                    size,
                    key,
                    cn: &cn,
                    note,
                    expanded,
                    label,
                    anchor,
                    editing,
                    active,
                    dragging,
                },
                &mut hits,
                layers,
                &mut top,
            );
        }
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
}
