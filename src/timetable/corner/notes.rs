use super::{
    clip, text_bounds, visible_above, CompactNote, Corner, LINE, NOTE_INSET, NOTE_SIZE, TAIL,
};
use crate::timetable::Grid;
use crate::Message;
use iced::{
    widget::{canvas, container, mouse_area, opaque, pin, space, stack, text_editor},
    Color, Element, Length, Rectangle, Size,
};
use unicode_segmentation::UnicodeSegmentation;

pub(super) fn place(rect: Rectangle, free: f32, width: f32, height: f32, size: Size) -> Rectangle {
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

fn note_bounds(content: &str, width: f32) -> Size {
    text_bounds(content, width, NOTE_SIZE, false)
}

fn note_width(content: &str) -> f32 {
    note_bounds(content, f32::INFINITY).width.ceil()
}

pub(super) fn expanded_size(content: &str, editing: bool) -> Size {
    let (min, padding) = if editing { (84., 16.) } else { (32., 12.) };
    // Both states leave 18 units for insets, including room for the caret.
    let bounds = note_bounds(content, 232. - 18.);
    Size::new(
        (bounds.width.ceil() + 18.).clamp(min, 232.),
        bounds.height.ceil().max(14.) + padding,
    )
}

pub(super) fn preview(note: &str, limit: f32, lines: usize) -> (String, Size) {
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

pub(in crate::timetable) fn has_color_glyph(text: &str) -> bool {
    text.chars().any(|c| {
        matches!(
            c as u32,
            0xFE0F | 0x2300..=0x23FF | 0x2600..=0x27BF | 0x1F000..=0x1FAFF
        )
    })
}

pub(in crate::timetable) fn note_covers_icon(grid: &Grid, note: &CompactNote) -> bool {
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

pub(in crate::timetable) fn note_needs_overlay(
    grid: &Grid,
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

fn note_tint(grid: &Grid, block: &dawkly_core::workspace::Block) -> Color {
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
    let paragraph = super::super::paint::paragraph(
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

pub(in crate::timetable) fn compact_note(
    grid: &Grid,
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
        let shown = crate::platform::links::display(note).0;
        grid.note_previews.get(index, &shown, limit, lines)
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

pub(in crate::timetable) fn canvas_note(
    grid: &Grid,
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

pub(in crate::timetable) fn paint_compact_note(
    f: &mut canvas::Frame,
    note: &CompactNote,
    vector_text: bool,
    labels: &super::super::paint::Labels,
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

pub(super) struct ExpandedOverlay<'a> {
    pub(super) item: iced::widget::Pin<'a, Message>,
    pub(super) tail: iced::widget::Pin<'a, Message>,
    pub(super) key: Corner,
    pub(super) anchor: Rectangle,
}

pub(super) struct NoteLayerArgs<'a, 'b> {
    pub(super) boxes: &'b [(usize, Rectangle, i64)],
    pub(super) n: usize,
    pub(super) size: Size,
    pub(super) key: Corner,
    pub(super) cn: &'b CompactNote,
    pub(super) note: &'a str,
    pub(super) expanded: bool,
    pub(super) label: String,
    pub(super) anchor: Rectangle,
    pub(super) editing: Option<&'a crate::editor::Editor>,
    pub(super) active: bool,
    pub(super) dragging: bool,
}

pub(super) fn push_note_layer<'a, 'b>(
    grid: &Grid,
    args: NoteLayerArgs<'a, 'b>,
    hits: &mut Vec<(Corner, Rectangle)>,
    mut layers: iced::widget::Stack<'a, Message>,
    top: &mut Option<ExpandedOverlay<'a>>,
) -> iced::widget::Stack<'a, Message> {
    let full = Rectangle {
        height: args.cn.compact.height + TAIL,
        ..args.cn.compact
    };
    let pieces = clip::exposed(
        full,
        visible_above(grid, args.boxes, args.n, full, args.size.height),
    );
    if let Some(parts) = &pieces {
        if parts.is_empty() && !args.expanded {
            return layers;
        }
        if !args.dragging {
            layers = push_exposed_note_hits(&args, parts, hits, layers);
        }
    } else if !args.dragging {
        hits.push((args.key, args.cn.compact));
    }
    // Stationary compact notes paint on the cached day canvas unless they
    // overlap their own card's emoji or contain an occluded color glyph
    // (Iced composites canvas color glyphs above canvas paths).
    if !args.expanded
        && !args.note.is_empty()
        && !note_needs_overlay(grid, args.boxes, args.n, args.size, args.cn, args.dragging)
    {
        return layers;
    }
    let tint = args.cn.tint;
    let width = args.anchor.width;
    let height = args.anchor.height;
    let item = note_bubble_element(&args, pieces.is_some(), tint, width, height);
    let item = pin(item).x(args.anchor.x).y(args.anchor.y);
    let tail = pin(canvas(Tail(tint)).width(7).height(6))
        .x(args.anchor.x + width - 9.)
        .y(args.anchor.y + height - 6. + TAIL);
    if args.expanded {
        *top = Some(ExpandedOverlay {
            item,
            tail,
            key: args.key,
            anchor: args.anchor,
        });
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
    layers
}

fn push_exposed_note_hits<'a>(
    args: &NoteLayerArgs<'a, '_>,
    parts: &[Rectangle],
    hits: &mut Vec<(Corner, Rectangle)>,
    mut layers: iced::widget::Stack<'a, Message>,
) -> iced::widget::Stack<'a, Message> {
    for part in parts
        .iter()
        .filter_map(|p| p.intersection(&args.cn.compact))
    {
        hits.push((args.key, part));
        if !args.expanded && args.note.is_empty() {
            let target = mouse_area(space().width(part.width).height(part.height))
                .interaction(iced::mouse::Interaction::Pointer)
                .on_press(Message::CornerEdit(args.key, false));
            layers = layers.push(pin(target).x(part.x).y(part.y));
        }
    }
    layers
}

fn note_bubble_element<'a>(
    args: &NoteLayerArgs<'a, '_>,
    clipped: bool,
    tint: Color,
    width: f32,
    height: f32,
) -> Element<'a, Message> {
    if let Some(e) = args.editing.filter(|_| args.active) {
        let has_selection = e.note.selection().is_some_and(|s| !s.is_empty());
        let input = text_editor(&e.note)
            .id("note")
            .on_action(Message::Edit)
            .key_binding(move |key| {
                use iced::keyboard::{key::Named, Key};
                match key.key {
                    Key::Named(Named::Enter) if !key.modifiers.shift() => {
                        Some(text_editor::Binding::Custom(Message::Save))
                    }
                    Key::Named(Named::Escape) => {
                        Some(text_editor::Binding::Custom(Message::Cancel))
                    }
                    _ => crate::text_menu::editor_key_binding(key, has_selection),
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
        return opaque(
            container(crate::text_menu::editor(&e.note, input))
                .width(width)
                .style(move |_| bubble(tint)),
        );
    }
    let ink = Color::from_rgb8(21, 38, 55);
    let linked = if args.expanded {
        crate::editor::linked_text(args.note, None, ink, NOTE_SIZE, LINE)
    } else {
        None
    };
    let content = linked.unwrap_or_else(|| {
        crate::editor::plain_text(args.label.clone(), NOTE_SIZE, LINE)
            .color(ink)
            .into()
    });
    let mut card = container(content)
        .padding(if args.expanded {
            [6., 9.]
        } else {
            [2., NOTE_INSET]
        })
        .width(width)
        .style(move |_| bubble(tint));
    if !args.expanded {
        card = card.height(height);
    }
    if args.dragging || (!args.expanded && clipped) {
        card.into()
    } else {
        mouse_area(card)
            .interaction(iced::mouse::Interaction::Pointer)
            .on_press(Message::CornerEdit(args.key, false))
            .into()
    }
}

#[cfg(test)]
mod tests {
    use super::super::Previews;
    use super::*;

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
