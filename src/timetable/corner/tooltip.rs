use super::text_bounds;
use crate::timetable::{Grid, HoveredLink};
use crate::Message;
use iced::{
    widget::{container, pin, text},
    Rectangle, Size,
};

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

pub(super) fn link_tooltip<'a>(link: &HoveredLink, size: Size) -> iced::widget::Pin<'a, Message> {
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
    pin(tip).x(x).y(y)
}

pub(super) fn next_block_hint<'a>(
    grid: &Grid,
    boxes: &[(usize, Rectangle, i64)],
    rect: Rectangle,
    start: i64,
    size: Size,
) -> Option<iced::widget::Pin<'a, Message>> {
    let r = grid.viewport.visible(rect, size.height)?;
    let label = countdown(start - grid.now);
    const PAD: u16 = 8;
    const SIZE: u32 = 11;
    let width = text_bounds(&label, f32::INFINITY, SIZE, false).width.ceil() + f32::from(2 * PAD);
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
    Some(pin(tip).x(pos.x).y(pos.y))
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
}
