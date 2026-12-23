//! Card controls live above the canvas. Hover and edit use the same anchor.
pub(super) mod clip;
use crate::{App, Message, Panel};
use iced::{
    widget::{canvas, container, mouse_area, opaque, pin, space, stack, text, text_editor},
    Color, Element, Length, Rectangle, Size,
};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Corner(pub usize, pub i64);

fn place(rect: Rectangle, free: f32, width: f32, height: f32, size: Size) -> Rectangle {
    let right = rect.x + rect.width - 3.;
    let width = width.min(size.width - 4.);
    let x = (right - width.min(free)).clamp(2., (size.width - width - 2.).max(2.));
    let height = height.min(size.height - 4.);
    let y = (rect.y + ((rect.height - 20.) / 2.).clamp(0., 3.))
        .clamp(2., (size.height - height - 2.).max(2.));
    Rectangle {
        x,
        y,
        width,
        height,
    }
}
const TAIL: f32 = 2.; // portion below the bubble body
const NOTE_SIZE: u32 = 12;
const LINE: iced_core::text::LineHeight = iced_core::text::LineHeight::Absolute(iced::Pixels(14.));
const NOTE_INSET: f32 = 7.;

fn note_bounds(content: &str, width: f32) -> Size {
    text_bounds(content, width, NOTE_SIZE, false)
}
pub(super) fn text_bounds(content: &str, width: f32, size: u32, bold: bool) -> Size {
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
fn note_width(content: &str) -> f32 {
    note_bounds(content, f32::INFINITY).width.ceil()
}

fn expanded_size(content: &str, editing: bool) -> Size {
    let (min, padding) = if editing { (84., 16.) } else { (32., 12.) };
    // Both states leave 18 units for insets, including room for the caret.
    let bounds = note_bounds(content, 232. - 18.);
    Size::new(
        (bounds.width.ceil() + 18.).clamp(min, 232.),
        bounds.height.ceil().max(14.) + padding,
    )
}

fn preview(note: &str, limit: f32, lines: usize) -> (String, Size) {
    let line = note.split_whitespace().collect::<Vec<_>>().join(" ");
    let room = limit - 2. * NOTE_INSET;
    let cuts: Vec<_> = line
        .grapheme_indices(true)
        .take(41)
        .map(|(i, _)| i)
        .collect();
    let fits = |label: &str| note_bounds(label, room).height <= 14. * lines as f32;
    let label = if cuts.len() <= 40 && fits(&line) {
        line
    } else {
        let n = cuts.partition_point(|&i| fits(&format!("{}…", &line[..i])));
        format!("{}…", line[..cuts[n.saturating_sub(1)]].trim_end())
    };
    let bounds = note_bounds(&label, room);
    let width = (note_width(&label) + 2. * NOTE_INSET).clamp(18., limit);
    (label, Size::new(width, bounds.height.max(14.) + 4.))
}

struct CachedNote {
    limit: f32,
    lines: usize,
    value: (String, Size),
}
#[derive(Default)]
pub(super) struct Previews(std::cell::RefCell<std::collections::HashMap<usize, CachedNote>>);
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
        let value = preview(note, limit, lines);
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
fn paint_tail(frame: &mut canvas::Frame, x: f32, y: f32, tint: Color) {
    frame.fill(
        &canvas::Path::new(|p| {
            p.move_to(iced::Point::new(x, y + 2.4));
            p.line_to(iced::Point::new(x + 5.25, y));
            p.line_to(iced::Point::new(x + 7., y + 6.));
            p.close();
            // Tiny-skia skips masking fully contained paths. Include the
            // antialias fringe in its bounds on every side without adding ink.
            for edge in [y - 1., y + 7.] {
                p.move_to(iced::Point::new(x - 1., edge));
                p.line_to(iced::Point::new(x + 8., edge));
            }
        }),
        tint,
    );
}

struct Tail(Color);
impl canvas::Program<Message> for Tail {
    type State = ();
    fn draw(
        &self,
        _: &(),
        renderer: &iced::Renderer,
        _: &iced::Theme,
        _: Rectangle,
        _: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = canvas::Frame::new(renderer, Size::new(7., 6.));
        paint_tail(&mut frame, 0., 0., self.0);
        vec![frame.into_geometry()]
    }
}
fn bubble(color: Color) -> iced::widget::container::Style {
    iced::widget::container::Style {
        background: Some(color.into()),
        text_color: Some(Color::from_rgb8(21, 38, 55)),
        border: iced::border::rounded(12),
        ..Default::default()
    }
}
fn countdown(minutes: i64) -> String {
    format!("Starts in {}", crate::editor::duration(minutes))
}

// Prefer the time gap above/below the block, then a free adjacent column.
// In a packed week the hint still paints above card decorations.
fn hint_position(
    rect: Rectangle,
    size: Size,
    width: f32,
    occupied: impl Fn(Rectangle) -> bool,
) -> iced::Point {
    let x = rect.x.clamp(2., (size.width - width - 2.).max(2.));
    let y = rect.y.clamp(2., (size.height - 24.).max(2.));
    let above = iced::Point::new(x, rect.y - 25.);
    let below = iced::Point::new(x, rect.y + rect.height + 3.);
    let sides = [
        iced::Point::new(rect.x + rect.width + 3., y),
        iced::Point::new(rect.x - width - 3., y),
    ];
    let ends = if rect.y > size.height / 2. {
        [above, below]
    } else {
        [below, above]
    };
    let mut fallback = None;
    for pos in ends.into_iter().chain(sides) {
        if pos.x < 0. || pos.y < 0. || pos.x + width > size.width || pos.y + 22. > size.height {
            continue;
        }
        fallback.get_or_insert(pos);
        if !occupied(Rectangle::new(pos, Size::new(width, 22.))) {
            return pos;
        }
    }
    fallback.unwrap_or(iced::Point::new(x, y))
}

pub(super) struct CompactNote {
    pub(super) r: Rectangle,
    pub(super) compact: Rectangle,
    pub(super) label: String,
    pub(super) tint: Color,
    pub(super) free: f32,
    pub(super) shared: bool,
    pub(super) has_icon: bool,
    pub(super) repeat: bool,
}

pub(super) fn has_color_glyph(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c as u32,
            0xFE0F | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x1F000..=0x1FAFF
        )
    })
}

pub(super) fn note_covers_icon(grid: &super::Grid, note: &CompactNote) -> bool {
    if !note.has_icon {
        return false;
    }
    let Some(icon) = grid.icon_rect(note.r) else {
        return false;
    };
    let bubble = Rectangle {
        height: note.compact.height + TAIL,
        ..note.compact
    };
    icon.intersects(&bubble)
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

pub(super) fn note_needs_overlay(
    grid: &super::Grid,
    boxes: &[(usize, Rectangle, i64)],
    n: usize,
    size: Size,
    note: &CompactNote,
    dragging: bool,
) -> bool {
    if note_covers_icon(grid, note) {
        return true;
    }
    if !has_color_glyph(&note.label) {
        return false;
    }
    if dragging {
        return true;
    }
    let bubble = Rectangle {
        height: note.compact.height + TAIL,
        ..note.compact
    };
    visible_above(grid, boxes, n, bubble, size.height).any(|other| bubble.intersects(&other))
}

fn note_tint(grid: &super::Grid, block: &dawkly_core::workspace::Block) -> Color {
    let accent = grid
        .color_for(block)
        .parse::<Color>()
        .unwrap_or(Color::WHITE);
    Color::from_rgb(
        0.81 + 0.19 * accent.r,
        0.81 + 0.19 * accent.g,
        0.81 + 0.19 * accent.b,
    )
}

fn wrapped_note_lines(content: &str, width: f32, height: f32) -> String {
    let paragraph = super::paint::paragraph(
        content,
        Size::new(width, height),
        NOTE_SIZE as f32,
        LINE,
        false,
    );
    let mut result = String::new();
    for (index, run) in paragraph.buffer().layout_runs().enumerate() {
        if run.line_top + 14. > height + 0.5 {
            break;
        }
        if index > 0 {
            result.push('\n');
        }
        let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
        let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
        result.push_str(&run.text[start..end]);
    }
    result
}

pub(super) fn compact_note(
    grid: &super::Grid,
    boxes: &[(usize, Rectangle, i64)],
    n: usize,
    size: Size,
    allow_offscreen: bool,
) -> Option<CompactNote> {
    let (index, rect, _) = boxes[n];
    let mut r = match grid.viewport.visible(rect, size.height) {
        Some(r) => r,
        None if allow_offscreen => Rectangle {
            y: rect.y - grid.viewport.offset(size.height),
            ..rect
        },
        None => return None,
    };
    if !allow_offscreen
        && (r.width < 19. || r.height < 10. || r.y < -10. || r.y > size.height - 10.)
    {
        return None;
    }
    let block = grid.display_block(index);
    let note = grid.note(block);
    let reaction = grid.reaction(block);
    let shared = reaction.is_some() && r.height < 40. && r.width >= 64.;
    let reserve = if shared { 20. } else { 0. };
    let (icon, repeat, free) = grid.heading(block, rect.width);
    let free = (free - reserve).max(18.);
    let available = grid.description_row(block, r.height).unwrap_or(
        r.height
            - if reaction.is_some() && !shared {
                19.
            } else {
                0.
            },
    );
    let lines = ((available - 9.) / 14.) as usize;
    let time_space = if !grid.times || lines < 2 {
        0.
    } else if grid.twelve {
        118.
    } else {
        86.
    };
    let limit = free.min(r.width - time_space - reserve).min(155.);
    let (mut compact_label, mut small) = if !note.is_empty() && lines > 0 && limit >= 36. {
        grid.note_previews.get(index, note, limit, lines)
    } else {
        (String::new(), Size::new(18., 18.))
    };
    // Decide once against the original preview. A pushed note cannot
    // change its own threshold as the pointer crosses a card edge.
    let original = place(r, free, small.width, small.height, size);
    for vis in visible_above(grid, boxes, n, original, size.height) {
        if clip::pushes(original, vis) {
            r.width = r.width.min(vis.x - r.x);
        }
    }
    let free = (free - (rect.width - r.width)).max(18.);
    if small.width > free || small.width > r.width - time_space - reserve {
        compact_label.clear();
        small = Size::new(18., 18.);
    }
    let compact = place(r, free, small.width, small.height, size);
    Some(CompactNote {
        r,
        compact,
        label: compact_label,
        tint: note_tint(grid, block),
        free,
        shared,
        has_icon: icon.is_some(),
        repeat,
    })
}

pub(super) fn canvas_note(
    grid: &super::Grid,
    boxes: &[(usize, Rectangle, i64)],
    idx: usize,
    size: Size,
    live: bool,
) -> Option<CompactNote> {
    let (index, _, base) = boxes[idx];
    let block = grid.display_block(index);
    let ghost = index >= grid.blocks.len();
    let unassigned = ghost && block.id.is_empty() && block.standalone();
    if unassigned
        || (!live && ghost)
        || (!live && grid.corner == Some(Corner(index, base)))
        || grid.note(block).is_empty()
    {
        return None;
    }
    compact_note(grid, boxes, idx, size, false)
        .filter(|n| !note_needs_overlay(grid, boxes, idx, size, n, live))
}

pub(super) fn paint_compact_note(
    f: &mut canvas::Frame,
    note: &CompactNote,
    vector_text: bool,
    labels: &super::paint::Labels,
) -> Option<canvas::Text> {
    let r = note.compact;
    let radius = 12_f32.min(r.height * 0.5).min(r.width * 0.5);
    f.fill(
        &canvas::Path::rounded_rectangle(r.position(), r.size(), radius.into()),
        note.tint,
    );
    let tx = r.x + r.width - 9.;
    let ty = r.y + r.height - 6. + TAIL;
    paint_tail(f, tx, ty, note.tint);
    if note.label.is_empty() {
        return None;
    }
    let width = (r.width - 2. * NOTE_INSET).max(1.);
    let height = (r.height - 4.).max(1.);
    let content = wrapped_note_lines(&note.label, width, height);
    let text = canvas::Text {
        content,
        position: iced::Point::new(r.x + NOTE_INSET, r.y + 2.),
        size: iced::Pixels(NOTE_SIZE as f32),
        line_height: LINE,
        font: iced::Font::with_name("Segoe UI"),
        shaping: iced::widget::text::Shaping::Advanced,
        color: Color::from_rgb8(21, 38, 55),
        ..canvas::Text::default()
    };
    if vector_text {
        labels.draw(f, text, r.x + r.width - 1., Some(r.y + r.height - 1.));
        None
    } else {
        Some(text)
    }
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
                const PAD: u16 = 8;
                const SIZE: u32 = 11;
                let max_w = (size.width - 8.).max(60.);
                let bounds = text_bounds(&link.raw, max_w - f32::from(2 * PAD), SIZE, false);
                let width = (bounds.width.ceil() + f32::from(2 * PAD)).min(max_w);
                let height = (bounds.height.ceil() + 8.).max(22.);
                let x = link.area.x.clamp(2., (size.width - width - 2.).max(2.));
                let y = if link.area.y + link.area.height + 4. + height <= size.height - 2. {
                    link.area.y + link.area.height + 4.
                } else {
                    (link.area.y - height - 4.).max(2.)
                };
                let tip = container(
                    text(link.raw.clone())
                        .size(SIZE)
                        .shaping(iced_core::text::Shaping::Advanced)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph),
                )
                .width(width)
                .padding([4, PAD])
                .style(crate::style::panel);
                hint = Some(pin(tip).x(x).y(y));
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
                if let Some(r) = grid.viewport.visible(rect, size.height) {
                    let label = countdown(block.start - grid.now);
                    const PAD: u16 = 8;
                    const SIZE: u32 = 11;
                    let width = text_bounds(&label, f32::INFINITY, SIZE, false).width.ceil()
                        + f32::from(2 * PAD);
                    let pos = hint_position(r, size, width, |area| {
                        boxes.iter().any(|(_, other, _)| {
                            grid.viewport
                                .visible(*other, size.height)
                                .is_some_and(|card| card.intersects(&area))
                        })
                    });
                    let tip = container(
                        text(label)
                            .size(SIZE)
                            .shaping(iced_core::text::Shaping::Advanced),
                    )
                    .width(width)
                    .padding([0, PAD])
                    .center_y(22)
                    .style(crate::style::panel);
                    hint = Some(pin(tip).x(pos.x).y(pos.y));
                }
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
            let r = cn.r;
            let compact = cn.compact;
            let free = cn.free;
            let shared = cn.shared;
            let repeat = cn.repeat;
            let has_icon = cn.has_icon;
            let tint = cn.tint;
            let note_label = cn.label.clone();
            let show_note =
                is_edit || (grid.notes && (hot || active || !note.is_empty()) && r.width >= 19.);
            let expanded = is_edit || (active && !note.is_empty());
            let (label, Size { width, height }) = if expanded {
                let draft = if is_edit {
                    editing.unwrap().note.text()
                } else if grid.compact_links {
                    crate::editor::compact_link_text(note)
                } else {
                    note.to_owned()
                };
                let size = expanded_size(&draft, is_edit);
                (draft, size)
            } else {
                (note_label, compact.size())
            };
            let anchor = place(r, free, width, height, size);
            if let Some(emoji) = reaction {
                let x = if shared && show_note {
                    anchor.x - 20.
                } else {
                    rect.x + rect.width - 21.
                };
                // Match the visual center of Segoe UI Emoji to the bubble's first line.
                let y = if shared {
                    anchor.y + if expanded { 6. } else { 2. }
                } else {
                    r.y + r.height - 19.
                };
                // Check the final anchor only. Hiding the reaction must never
                // change the note's placement or leave an invisible hit target.
                let touches = |top: f32, height: f32| y < r.y + top + height && y + 18. > r.y + top;
                let covers_text = || {
                    if r.height < 12. || y >= r.y + 30. {
                        return false;
                    }
                    let top = 4. + super::layout::offsets(r.height as f64, grid.times).0 as f32;
                    let room = x - r.x - 7.;
                    if touches(top, 16.) {
                        let title = text_bounds(grid.name(block), f32::INFINITY, 12, true).width;
                        let extras =
                            if has_icon { 18. } else { 0. } + if repeat { 14. } else { 0. };
                        if room < title + extras {
                            return true;
                        }
                    }
                    grid.time_row(r.height).is_some_and(|top| {
                        touches(top, 12.)
                            && room
                                < text_bounds(&grid.interval(block, day), f32::INFINITY, 10, false)
                                    .width
                    })
                };
                if x >= r.x && y >= 0. && y + 17. < size.height && !covers_text() {
                    let (x, y) = movement.map_or((x, y), |m| {
                        let center = m.point(iced::Point::new(x + 9., y + 9.));
                        (center.x - 9., center.y - 9.)
                    });
                    let area = Rectangle::new(iced::Point::new(x, y), Size::new(18., 18.));
                    let label = container(crate::editor::reaction_label(emoji, 14)).center(18);
                    let edit = || {
                        Message::At(
                            Rectangle::new(
                                grid.bounds.get().unwrap_or_default().position()
                                    + iced::Vector::new(rect.x, y),
                                Size::new(rect.width, 18.),
                            ),
                            Box::new(Message::CornerEdit(key, true)),
                        )
                    };
                    // Keep the glyph anchored. Only the exposed pixels can receive clicks.
                    match clip::exposed(area, visible_above(grid, &boxes, n, area, size.height)) {
                        Some(pieces) if pieces.is_empty() => {}
                        Some(pieces) => {
                            if !dragging {
                                for part in &pieces {
                                    let target =
                                        mouse_area(space().width(part.width).height(part.height))
                                            .interaction(iced::mouse::Interaction::Pointer)
                                            .on_press(edit());
                                    layers = layers.push(pin(target).x(part.x).y(part.y));
                                }
                            }
                            layers = layers.push(Element::new(clip::BehindCards {
                                inner: pin(label)
                                    .x(x)
                                    .y(y)
                                    .width(Length::Fill)
                                    .height(Length::Fill)
                                    .into(),
                                pieces,
                            }));
                        }
                        None if dragging => layers = layers.push(pin(label).x(x).y(y)),
                        None => {
                            let item = mouse_area(label)
                                .interaction(iced::mouse::Interaction::Pointer)
                                .on_press(edit());
                            layers = layers.push(pin(item).x(x).y(y));
                        }
                    }
                }
            }
            if !show_note {
                continue;
            }
            let full = Rectangle {
                height: compact.height + TAIL,
                ..compact
            };
            let pieces = clip::exposed(full, visible_above(grid, &boxes, n, full, size.height));
            if let Some(parts) = &pieces {
                if parts.is_empty() && !expanded {
                    continue;
                }
                if !dragging {
                    for part in parts.iter().filter_map(|p| p.intersection(&compact)) {
                        hits.push((key, part));
                        if !expanded && note.is_empty() {
                            let target = mouse_area(space().width(part.width).height(part.height))
                                .interaction(iced::mouse::Interaction::Pointer)
                                .on_press(Message::CornerEdit(key, false));
                            layers = layers.push(pin(target).x(part.x).y(part.y));
                        }
                    }
                }
            } else if !dragging {
                hits.push((key, compact));
            }
            // Stationary compact notes paint on the cached day canvas unless they
            // overlap their own card's emoji or contain an occluded color glyph
            // (Iced composites canvas color glyphs above canvas paths).
            if !expanded
                && !note.is_empty()
                && !note_needs_overlay(grid, &boxes, n, size, &cn, dragging)
            {
                continue;
            }
            let item: Element<Message> = if let Some(e) = editing.filter(|_| active) {
                let input = text_editor(&e.note)
                    .id("note")
                    .on_action(Message::Edit)
                    .key_binding(|key| {
                        use iced::keyboard::{key::Named, Key};
                        match key.key {
                            Key::Named(Named::Enter) if !key.modifiers.shift() => {
                                Some(text_editor::Binding::Custom(Message::Save))
                            }
                            Key::Named(Named::Escape) => {
                                Some(text_editor::Binding::Custom(Message::Cancel))
                            }
                            _ => text_editor::Binding::from_key_press(key),
                        }
                    })
                    .style(move |_, _| text_editor::Style {
                        background: tint.into(),
                        border: iced::border::rounded(12),
                        placeholder: Color::BLACK,
                        value: Color::from_rgb8(21, 38, 55),
                        selection: Color::from_rgb8(145, 180, 240),
                    })
                    .size(NOTE_SIZE)
                    .line_height(LINE)
                    .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                    .padding(8)
                    .height(Length::Shrink);
                opaque(
                    container(crate::text_menu::editor(&e.note, input))
                        .width(width)
                        .style(move |_| bubble(tint)),
                )
            } else {
                let ink = Color::from_rgb8(21, 38, 55);
                let linked = if expanded {
                    crate::editor::linked_text(note, None, ink, NOTE_SIZE, LINE, grid.compact_links)
                } else {
                    None
                };
                let content = linked.unwrap_or_else(|| {
                    crate::editor::plain_text(label, NOTE_SIZE, LINE)
                        .color(ink)
                        .into()
                });
                let mut card = container(content)
                    .padding(if expanded { [6., 9.] } else { [2., NOTE_INSET] })
                    .width(width)
                    .style(move |_| bubble(tint));
                if !expanded {
                    card = card.height(height);
                }
                if dragging || (!expanded && pieces.is_some()) {
                    card.into()
                } else {
                    mouse_area(card)
                        .interaction(iced::mouse::Interaction::Pointer)
                        .on_press(Message::CornerEdit(key, false))
                        .into()
                }
            };
            let item = pin(item).x(anchor.x).y(anchor.y);
            let tail = pin(canvas(Tail(tint)).width(7).height(6))
                .x(anchor.x + width - 9.)
                .y(anchor.y + height - 6. + TAIL);
            if expanded {
                top = Some((item, tail, key, anchor));
            } else if let Some(pieces) = pieces {
                let clipped: Element<Message> = Element::new(clip::BehindCards {
                    inner: stack![item, tail]
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                    pieces,
                });
                layers = layers.push(clipped);
            } else {
                layers = layers.push(item).push(tail);
            }
        }
        if editing.is_some() {
            layers = layers.push(
                mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Message::Save)
                    .on_right_press(Message::Save),
            );
        }
        if let Some((top, tail, key, expanded)) = top {
            hits.push((key, expanded));
            layers = layers.push(top).push(tail);
        }
        if let Some(hint) = hint {
            layers = layers.push(hint);
        }
        layers.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn countdown_uses_elapsed_units() {
        for (minutes, expected) in [
            (1, "1 min"),
            (59, "59 min"),
            (60, "1h"),
            (357, "5h 57 min"),
            (1439, "23h 59 min"),
        ] {
            assert_eq!(countdown(minutes), format!("Starts in {expected}"));
        }
    }
    #[test]
    fn hint_avoids_the_following_card_and_stays_inside_the_view() {
        let size = Size::new(640., 360.);
        let card = Rectangle {
            x: 500.,
            y: 70.,
            width: 140.,
            height: 60.,
        };
        let next = Rectangle { y: 130., ..card };
        let pos = hint_position(card, size, 105., |area| area.intersects(&next));
        assert!(pos.y + 22. <= card.y);
        let pos = hint_position(
            Rectangle {
                y: 0.,
                height: 360.,
                ..card
            },
            size,
            124.,
            |_| false,
        );
        assert!(pos.x + 124. < card.x && pos.y >= 0.);
    }
    #[test]
    fn expanded_notes_fit_narrow_letters_and_wrap_long_tokens() {
        let line = "strsrts".to_owned() + &"t".repeat(26);
        for editing in [false, true] {
            let size = expanded_size(&line, editing);
            assert_eq!(size.width, note_width(&line) + 18.);
            assert!(size.width < 232.);
            assert!(expanded_size(&line.repeat(5), editing).height > size.height);
            assert_eq!(
                expanded_size(&format!("{line}\n{line}"), editing).width,
                size.width
            );
        }
    }
    #[test]
    fn compact_note_fits_the_actual_letters() {
        let narrow = "stqgtsiiiiiiii";
        let (label, size) = preview(narrow, 95., 1);
        assert_eq!(label, narrow);
        assert_eq!(size.width, note_width(narrow) + 14.);
        let (label, size) = preview(&"W".repeat(40), 75., 1);
        assert!(label.ends_with('…') && size.width <= 75.);
        assert!(note_width(&label.replace('…', "W…")) > 61.);
        assert_eq!(preview("i", 75., 1), ("i".into(), Size::new(18., 18.)));
    }
    #[test]
    fn more_vertical_space_reveals_the_note() {
        let cache = Previews::default();
        let note = "Bring the signed forms";
        assert!(cache.get(0, note, 76., 1).0.ends_with('…'));
        let (label, size) = cache.get(0, note, 76., 4);
        assert_eq!(label, note);
        assert!(size.height > 18. && size.height <= 60.);
    }
    #[test]
    fn bubble_grows_left_then_right_and_stays_in_view() {
        let size = Size::new(500., 320.);
        let r = Rectangle {
            x: 100.,
            y: 280.,
            width: 200.,
            height: 38.,
        };
        let short = place(r, 80., 40., 18., size);
        let long = place(r, 80., 210., 95., size);
        assert_eq!(short.x, 257.);
        assert_eq!(long.x, 217.);
        assert!(long.y + long.height <= size.height);
        let edge = place(Rectangle { x: 300., ..r }, 80., 210., 95., size);
        assert!(edge.x + edge.width <= size.width);
    }
}

#[test]
fn stray_note_tail_under_popup() {
    use iced::{Font, Pixels, Theme};
    use iced_graphics::Viewport;
    let bounds = Rectangle::with_size(Size::new(96., 64.));
    for scale in [1., 1.25, 1.5, 1.75, 2.] {
        let size = Size::new((96. * scale) as u32, (64. * scale) as u32);
        let viewport = Viewport::with_physical_size(size, scale);
        let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
        let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
        for dx in 0..8 {
            for dy in 0..8 {
                let x = 42. + dx as f32 * 0.125;
                let y = 18. + dy as f32 * 0.125;
                let tail = pin(canvas(Tail(Color::from_rgb8(241, 225, 215)))
                    .width(7)
                    .height(6))
                .x(x)
                .y(y);
                let pane = container(space())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(crate::style::popup);
                let root = stack![space().width(Length::Fill).height(Length::Fill), tail, pane];
                let mut renderer = iced::Renderer::new(Font::default(), Pixels(14.));
                let mut ui = iced_runtime::UserInterface::build(
                    root,
                    bounds.size(),
                    Default::default(),
                    &mut renderer,
                );
                ui.draw(
                    &mut renderer,
                    &Theme::Dark,
                    &Default::default(),
                    iced::mouse::Cursor::Unavailable,
                );
                renderer.draw(
                    &mut pixels.as_mut(),
                    &mut mask,
                    &viewport,
                    &[bounds],
                    Color::BLACK,
                );
                let fresh = pixels.data().to_vec();
                for _ in 0..16 {
                    renderer.draw(
                        &mut pixels.as_mut(),
                        &mut mask,
                        &viewport,
                        &[Rectangle {
                            x,
                            y,
                            width: 7.,
                            height: 6.,
                        }],
                        Color::BLACK,
                    );
                }
                assert!(
                    pixels.data() == fresh,
                    "note leaked through popup at {scale}x ({x}, {y})"
                );
            }
        }
    }
}
