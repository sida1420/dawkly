use super::{clip, text_bounds, visible_above, Corner};
use crate::timetable::wiggle::Motion;
use crate::timetable::{layout, Grid};
use crate::Message;
use dawkly_core::workspace::Block;
use iced::{
    widget::{container, mouse_area, pin, space},
    Element, Length, Rectangle, Size,
};

struct ReactionPlacement<'a> {
    block: &'a Block,
    day: i64,
    r: Rectangle,
    has_icon: bool,
    repeat: bool,
    x: f32,
    y: f32,
}

fn covers_text(grid: &Grid, p: ReactionPlacement<'_>) -> bool {
    let ReactionPlacement {
        block,
        day,
        r,
        has_icon,
        repeat,
        x,
        y,
    } = p;
    if r.height < 12. || y >= r.y + 30. {
        return false;
    }
    let touches = |top: f32, height: f32| y < r.y + top + height && y + 18. > r.y + top;
    let top = 4. + layout::offsets(r.height as f64, grid.times).0 as f32;
    let room = x - r.x - 7.;
    if touches(top, 16.) {
        let title = text_bounds(grid.name(block), f32::INFINITY, 12, true).width;
        let extras = if has_icon { 18. } else { 0. } + if repeat { 14. } else { 0. };
        if room < title + extras {
            return true;
        }
    }
    grid.time_row(r.height).is_some_and(|top| {
        touches(top, 12.)
            && room < text_bounds(&grid.interval(block, day), f32::INFINITY, 10, false).width
    })
}

pub(super) struct ReactionLayerArgs<'b> {
    pub(super) boxes: &'b [(usize, Rectangle, i64)],
    pub(super) n: usize,
    pub(super) size: Size,
    pub(super) rect: Rectangle,
    pub(super) r: Rectangle,
    pub(super) day: i64,
    pub(super) key: Corner,
    pub(super) block: &'b Block,
    pub(super) has_icon: bool,
    pub(super) repeat: bool,
    pub(super) shared_anchor: Option<Rectangle>,
    pub(super) show_note: bool,
    pub(super) expanded: bool,
    pub(super) dragging: bool,
    pub(super) movement: Option<Motion>,
    pub(super) emoji: &'b str,
}

pub(super) fn push_reaction_layer<'a, 'b>(
    grid: &Grid,
    args: ReactionLayerArgs<'b>,
    mut layers: iced::widget::Stack<'a, Message>,
) -> iced::widget::Stack<'a, Message> {
    let ReactionLayerArgs {
        boxes,
        n,
        size,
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
        dragging,
        movement,
        emoji,
    } = args;
    let x = if let Some(anchor) = shared_anchor.filter(|_| show_note) {
        anchor.x - 20.
    } else {
        rect.x + rect.width - 21.
    };
    // Match the visual center of Segoe UI Emoji to the bubble's first line.
    let y = if let Some(anchor) = shared_anchor {
        anchor.y + if expanded { 6. } else { 2. }
    } else {
        r.y + r.height - 19.
    };
    // Check the final anchor only. Hiding the reaction must never
    // change the note's placement or leave an invisible hit target.
    if x < r.x
        || y < 0.
        || y + 17. >= size.height
        || covers_text(
            grid,
            ReactionPlacement {
                block,
                day,
                r,
                has_icon,
                repeat,
                x,
                y,
            },
        )
    {
        return layers;
    }
    let (x, y) = movement.map_or((x, y), |m| {
        let center = m.point(iced::Point::new(x + 9., y + 9.));
        (center.x - 9., center.y - 9.)
    });
    let area = Rectangle::new(iced::Point::new(x, y), Size::new(18., 18.));
    let label = container(crate::editor::emoji_view(emoji, 14)).center(18);
    let edit = || {
        Message::At(
            Rectangle::new(
                grid.bounds.get().unwrap_or_default().position() + iced::Vector::new(rect.x, y),
                Size::new(rect.width, 18.),
            ),
            Box::new(Message::CornerEdit(key, true)),
        )
    };
    // Keep the glyph anchored. Only the exposed pixels can receive clicks.
    match clip::exposed(area, visible_above(grid, boxes, n, area, size.height)) {
        Some(pieces) if pieces.is_empty() => {}
        Some(pieces) => {
            if !dragging {
                for part in &pieces {
                    let target = mouse_area(space().width(part.width).height(part.height))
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
    layers
}
