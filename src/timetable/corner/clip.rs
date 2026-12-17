//! Occlusion of compact notes, reactions and resize handles by cards later in paint order.
use crate::Message;
use iced::{Element, Length, Rectangle, Size};

/// None leaves the original widget intact. An empty clip means no visible pixels.
pub(in crate::timetable) fn exposed(
    full: Rectangle,
    cards: impl Iterator<Item = Rectangle>,
) -> Option<Vec<Rectangle>> {
    let mut covers = cards.filter(|card| full.intersects(card));
    let mut pieces: Vec<_> = subtract(full, covers.next()?).collect();
    for card in covers {
        if pieces.is_empty() {
            break;
        }
        pieces = pieces
            .into_iter()
            .flat_map(|part| subtract(part, card))
            .collect();
    }
    Some(pieces)
}

pub(super) fn pushes(note: Rectangle, card: Rectangle) -> bool {
    note.intersection(&card)
        .is_some_and(|part| part.height > note.height * 0.5)
}

// The canvas paints first. Clip the overlaid widget to the parts of its
// original rectangle still exposed by cards above it, without reflowing text.
fn subtract(area: Rectangle, cover: Rectangle) -> impl Iterator<Item = Rectangle> {
    let cut = area
        .intersection(&cover)
        .unwrap_or(Rectangle { height: 0., ..area });
    [
        Rectangle {
            height: cut.y - area.y,
            ..area
        },
        Rectangle {
            y: cut.y + cut.height,
            height: area.y + area.height - cut.y - cut.height,
            ..area
        },
        Rectangle {
            x: area.x,
            width: cut.x - area.x,
            ..cut
        },
        Rectangle {
            x: cut.x + cut.width,
            width: area.x + area.width - cut.x - cut.width,
            ..cut
        },
    ]
    .into_iter()
    .filter(|r| r.width > 0. && r.height > 0.)
}

pub(super) struct BehindCards<'a> {
    pub(super) inner: Element<'a, Message>,
    pub(super) pieces: Vec<Rectangle>,
}
impl iced_core::Widget<Message, iced::Theme, iced::Renderer> for BehindCards<'_> {
    fn tag(&self) -> iced_core::widget::tree::Tag {
        iced_core::widget::tree::Tag::of::<BehindCards<'static>>()
    }
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }
    fn children(&self) -> Vec<iced_core::widget::Tree> {
        vec![iced_core::widget::Tree::new(&self.inner)]
    }
    fn diff(&self, tree: &mut iced_core::widget::Tree) {
        tree.children[0].diff(&self.inner);
    }
    fn layout(
        &mut self,
        tree: &mut iced_core::widget::Tree,
        renderer: &iced::Renderer,
        limits: &iced_core::layout::Limits,
    ) -> iced_core::layout::Node {
        self.inner
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn draw(
        &self,
        tree: &iced_core::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &iced::Theme,
        style: &iced_core::renderer::Style,
        layout: iced_core::Layout<'_>,
        cursor: iced::mouse::Cursor,
        viewport: &Rectangle,
    ) {
        use iced_core::Renderer as _;
        let origin = layout.position() - iced::Point::ORIGIN;
        for rect in &self.pieces {
            if let Some(clip) = (*rect + origin).intersection(viewport) {
                renderer.with_layer(clip, |r| {
                    self.inner.as_widget().draw(
                        &tree.children[0],
                        r,
                        theme,
                        style,
                        layout,
                        cursor,
                        &clip,
                    )
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn full_cover_and_no_cover_are_distinct() {
        let area = Rectangle::with_size(Size::new(80., 32.));
        let half = Rectangle { width: 40., ..area };
        let right = Rectangle { x: 40., ..half };
        assert_eq!(exposed(area, std::iter::empty()), None);
        assert_eq!(exposed(area, [half].into_iter()), Some(vec![right]));
        assert_eq!(exposed(area, [right, half].into_iter()), Some(vec![]));
    }
    #[test]
    fn push_only_past_half() {
        let note = Rectangle {
            x: 10.,
            y: 10.,
            width: 80.,
            height: 32.,
        };
        let card = |y| Rectangle {
            x: 25.,
            y,
            width: 80.,
            height: 120.,
        };
        assert!(!pushes(note, card(27.)));
        assert!(!pushes(note, card(26.)));
        assert!(pushes(note, card(25.)));
        assert_eq!(
            subtract(note, card(26.))
                .map(|p| p.width * p.height)
                .sum::<f32>(),
            80. * 16. + 15. * 16.
        );
    }
}
