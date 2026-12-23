//! Position the parent in normal layout. Only the active child floats above it.
//! Sibling Iced floats both receive the same press, even when one covers the other.
use super::{datetime::Picker, Editor};
use crate::{App, Message};
use iced::{Element, Length, Point, Rectangle, Renderer, Size, Theme};
use iced_core::{
    layout, mouse, overlay,
    widget::{Operation, Tree},
    Layout, Widget,
};

pub(super) fn anchored<'a>(
    pane: impl Into<Element<'a, Message>>,
    anchor: Rectangle,
) -> Element<'a, Message> {
    Element::new(Anchored {
        pane: pane.into(),
        anchor,
    })
}
fn child_layout(l: Layout<'_>) -> Layout<'_> {
    l.children()
        .next()
        .unwrap_or_else(|| unreachable!("Anchored has one child"))
}

struct Anchored<'a> {
    pane: Element<'a, Message>,
    anchor: Rectangle,
}
impl Widget<Message, Theme, Renderer> for Anchored<'_> {
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.pane)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.pane));
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        let size = limits.max();
        let child = self.pane.as_widget_mut().layout(
            &mut tree.children[0],
            renderer,
            &layout::Limits::new(
                Size::ZERO,
                Size::new((size.width - 24.).max(0.), (size.height - 54.).max(0.)),
            ),
        );
        let x = super::panel_x(self.anchor, child.size().width, Rectangle::with_size(size));
        let y = self
            .anchor
            .y
            .min(size.height - child.size().height - 8.)
            .max(38.);
        layout::Node::with_children(size, vec![child.move_to(Point::new(x, y))])
    }
    fn operate(&mut self, t: &mut Tree, l: Layout<'_>, r: &Renderer, op: &mut dyn Operation) {
        self.pane
            .as_widget_mut()
            .operate(&mut t.children[0], child_layout(l), r, op)
    }
    fn update(
        &mut self,
        t: &mut Tree,
        event: &iced::Event,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        r: &Renderer,
        clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut iced_core::Shell<'_, Message>,
        view: &Rectangle,
    ) {
        self.pane.as_widget_mut().update(
            &mut t.children[0],
            event,
            child_layout(l),
            cursor,
            r,
            clipboard,
            shell,
            view,
        )
    }
    fn mouse_interaction(
        &self,
        t: &Tree,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        view: &Rectangle,
        r: &Renderer,
    ) -> mouse::Interaction {
        self.pane
            .as_widget()
            .mouse_interaction(&t.children[0], child_layout(l), cursor, view, r)
    }
    fn draw(
        &self,
        t: &Tree,
        r: &mut Renderer,
        theme: &Theme,
        style: &iced_core::renderer::Style,
        l: Layout<'_>,
        cursor: mouse::Cursor,
        view: &Rectangle,
    ) {
        self.pane.as_widget().draw(
            &t.children[0],
            r,
            theme,
            style,
            child_layout(l),
            cursor,
            view,
        )
    }
    fn overlay<'a>(
        &'a mut self,
        t: &'a mut Tree,
        l: Layout<'a>,
        r: &Renderer,
        v: &Rectangle,
        offset: iced::Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        self.pane
            .as_widget_mut()
            .overlay(&mut t.children[0], child_layout(l), r, v, offset)
    }
}

impl App {
    fn more_submenu<'a>(
        &'a self,
        e: &'a Editor,
        layers: iced::widget::Stack<'a, Message>,
    ) -> Element<'a, Message> {
        use iced::widget::{container, float, mouse_area, opaque};
        let first = self.grid.first_selected();
        let single = self.grid.selected.len() == 1;
        let reactions =
            single && super::settings::hidden(&self.session.data.preferences, "reactions");
        let mut items = iced::widget::column(self.menu_buttons(e, super::Panel::More));
        if reactions {
            items = items.push(self.quick_reactions(first, e.marked));
        }
        let panel = container(crate::style::scroll(items))
            .width(if reactions { 268 } else { 188 })
            .padding(7)
            .style(crate::style::popup);
        let child = mouse_area(opaque(crate::style::shadowed(
            panel,
            crate::style::POPUP_RADIUS,
        )))
        .on_enter(Message::MoreHover(super::MoreTarget::Submenu, true))
        .on_exit(Message::MoreHover(super::MoreTarget::Submenu, false));
        let size = e.menu_size;
        let anchor = e
            .anchor
            .unwrap_or(iced::Rectangle::with_size(iced::Size::ZERO));
        let child = float(child).translate(move |bounds, view| {
            let x = super::panel_x(anchor, size.width, view);
            let right = x + size.width - 4.;
            let left = x - bounds.width + 4.;
            let top = anchor.y.min(view.height - size.height - 8.).max(38.);
            let bottom = top + size.height;
            // Align the first action with the trigger above the optional reaction strip.
            let strip = if single && !reactions { 33. } else { 0. };
            let mut y = bottom - strip - 35. - 2. * 7.;
            let x = if right + bounds.width <= view.width - 8. {
                right
            } else if left >= 8. {
                left
            } else {
                y = if bottom + bounds.height - 4. <= view.height - 8. {
                    bottom - 4.
                } else {
                    top - bounds.height + 4.
                };
                x
            };
            iced::Vector::new(
                x.clamp(6., (view.width - bounds.width - 6.).max(6.)) - bounds.x,
                y.clamp(38., (view.height - bounds.height - 6.).max(38.)) - bounds.y,
            )
        });
        layers
            .push(container(child).padding(iced::Padding::default().top(46.)))
            .into()
    }

    pub fn with_picker<'a>(
        &'a self,
        e: &'a Editor,
        layers: iced::widget::Stack<'a, Message>,
    ) -> Element<'a, Message> {
        use iced::widget::{container, float, mouse_area, opaque, space};
        let first = self.grid.first_selected();
        let schedule = &self.session.data.schedule;
        if e.panel == super::Panel::More && !e.reactions_open {
            return self.more_submenu(e, layers);
        }
        let content = if let Some(p) = e.picker {
            let panel = self.date_time_panel(p);
            match p {
                Picker::Clock(..) => container(panel),
                Picker::Calendar(..) => container(panel.width(248)),
            }
        } else {
            let side = if e.icons_open {
                crate::activity_icon::picker(e, e.icon.as_deref(), schedule.recent_reactions())
            } else if e.reactions_open {
                self.emoji_panel(e, first)
            } else if let Some(values) = e.hsv {
                super::color::custom(e, values)
            } else {
                return layers.into();
            };
            container(crate::style::scroll(side))
                .width(270)
                .max_height(280)
        };
        let popup = content.padding(8).style(crate::style::popup);
        let parent = e.anchor;
        let width = if e.reactions_open { 268. } else { 390. };
        let at = e.picker.map(|_| e.picker_anchor);
        let child = float(opaque(crate::style::shadowed(
            popup,
            crate::style::POPUP_RADIUS,
        )))
        .translate(move |bounds, view| {
            let (x, y) = if let Some(at) = at {
                let y = if at.y + 20. + bounds.height > view.height - 6. {
                    at.y - 20. - bounds.height
                } else {
                    at.y + 20.
                };
                (at.x + 14. - bounds.width, y)
            } else {
                let x = parent.map_or((view.width - width) / 2., |a| {
                    super::panel_x(a, width, view)
                });
                let right = x + width + 4.;
                let left = x - 4. - bounds.width;
                let y = parent.map_or((view.height - bounds.height) / 2., |a| a.y);
                (
                    if right + bounds.width <= view.width - 8. || x < view.width - right {
                        right
                    } else {
                        left
                    },
                    y,
                )
            };
            iced::Vector::new(
                x.clamp(6., (view.width - bounds.width - 6.).max(6.)) - bounds.x,
                y.clamp(38., (view.height - bounds.height - 6.).max(38.)) - bounds.y,
            )
        });
        let outside = mouse_area(space().width(Length::Fill).height(Length::Fill))
            .on_press(Message::Cancel)
            .on_right_press(Message::Cancel)
            .interaction(mouse::Interaction::Idle);
        layers.push(outside).push(child).into()
    }
}
