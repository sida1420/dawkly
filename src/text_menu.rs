//! Native text commands are delivered only to the clicked Iced field.
mod win32;

use crate::Message;
use iced::{
    keyboard::{
        self,
        key::{Code, Named, Physical},
        Key, Modifiers,
    },
    mouse::{self, Button},
    widget::{text_editor, text_input},
    Element, Event, Length, Rectangle, Renderer, Size, Theme,
};
use iced_core::{
    clipboard, layout, renderer, text,
    widget::{operation::TextInput, tree, Operation, Tree},
    Clipboard, Layout, Shell, Widget,
};
#[cfg(test)]
use win32::{colorref, item_flags};

pub fn input<'a>(field: iced::widget::TextInput<'a, Message>) -> Element<'a, Message> {
    Element::new(Field {
        inner: field.style(crate::style::input).into(),
        content: None,
    })
}

pub fn editor<'a>(
    content: &'a text_editor::Content,
    field: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(Field {
        inner: field.into(),
        content: Some(content),
    })
}

pub fn editor_key_binding(
    k: text_editor::KeyPress,
    has_selection: bool,
) -> Option<text_editor::Binding<Message>> {
    use text_editor::{Binding, Motion};
    if !matches!(k.status, text_editor::Status::Focused { .. }) {
        return None;
    }
    let jump = k.modifiers.jump() && !k.modifiers.alt();
    match k.modified_key.as_ref() {
        Key::Named(Named::Backspace) if jump => Some(if has_selection {
            Binding::Backspace
        } else {
            Binding::Sequence(vec![Binding::Select(Motion::WordLeft), Binding::Backspace])
        }),
        Key::Named(Named::Delete) if jump => Some(if has_selection {
            Binding::Delete
        } else {
            Binding::Sequence(vec![Binding::Select(Motion::WordRight), Binding::Delete])
        }),
        Key::Named(Named::Insert) if jump && !k.modifiers.shift() => Some(Binding::Copy),
        Key::Named(Named::Insert)
            if k.modifiers.shift() && !k.modifiers.control() && !k.modifiers.alt() =>
        {
            Some(Binding::Paste)
        }
        Key::Named(Named::Delete)
            if k.modifiers.shift() && !k.modifiers.control() && !k.modifiers.alt() =>
        {
            Some(Binding::Cut)
        }
        _ => Binding::from_key_press(k),
    }
}

struct Field<'a> {
    inner: Element<'a, Message>,
    content: Option<&'a text_editor::Content>,
}

#[derive(Default)]
struct State {
    pressed: bool,
    modifiers: Modifiers,
    is_dark: std::cell::Cell<bool>,
}

impl Field<'_> {
    fn selection(&self, tree: &Tree) -> bool {
        if let Some(content) = self.content {
            let state = tree
                .state
                .downcast_ref::<text_editor::State<text::highlighter::PlainText>>();
            state.is_focused() && content.selection().is_some_and(|s| !s.is_empty())
        } else {
            let state = tree
                .state
                .downcast_ref::<text_input::State<<Renderer as text::Renderer>::Paragraph>>();
            state.is_focused()
                && state
                    .cursor()
                    .selection(&text_input::Value::new(state.text()))
                    .is_some()
        }
    }
}

impl Widget<Message, Theme, Renderer> for Field<'_> {
    fn size(&self) -> Size<Length> {
        self.inner.as_widget().size()
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }
    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.inner)]
    }
    fn diff(&self, tree: &mut Tree) {
        tree.children[0].diff(&self.inner);
    }
    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.inner
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }
    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        op: &mut dyn Operation,
    ) {
        self.inner
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, op);
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        tree.state
            .downcast_ref::<State>()
            .is_dark
            .set(theme.extended_palette().is_dark);
        self.inner.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.inner.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let child = &mut tree.children[0];
        let over = cursor.is_over(layout.bounds()) && cursor.is_over(*viewport);
        let selected =
            over && matches!(
                event,
                Event::Mouse(
                    mouse::Event::ButtonPressed(Button::Right)
                        | mouse::Event::ButtonReleased(Button::Right)
                )
            ) && self.selection(child);
        let mut send = |event: &Event| {
            self.inner.as_widget_mut().update(
                child, event, layout, cursor, renderer, clipboard, shell, viewport,
            )
        };
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(Button::Right)) => {
                state.pressed = over;
                if !selected {
                    send(&Event::Mouse(mouse::Event::ButtonPressed(Button::Left)));
                    if over {
                        send(&Event::Mouse(mouse::Event::ButtonReleased(Button::Left)));
                    }
                }
                if over {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(Button::Right))
                if std::mem::take(&mut state.pressed) =>
            {
                shell.capture_event();
                if over {
                    let paste = clipboard
                        .read(clipboard::Kind::Standard)
                        .is_some_and(|s| !s.is_empty());
                    if let Some(command) =
                        win32::popup(menu_entries(selected, paste), state.is_dark.get())
                    {
                        for event in command.events(state.modifiers) {
                            self.inner.as_widget_mut().update(
                                child, &event, layout, cursor, renderer, clipboard, shell, viewport,
                            );
                        }
                        shell.request_redraw();
                    }
                }
            }
            _ => {
                match event {
                    Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => state.modifiers = *m,
                    Event::Window(iced::window::Event::Unfocused) => state.pressed = false,
                    _ => {}
                }
                send(event);
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Command {
    Cut,
    Copy,
    Paste,
    Delete,
    SelectAll,
}

impl Command {
    // Use the widget's own selection, clipboard, validation and change handlers.
    fn events(self, previous: Modifiers) -> [Event; 4] {
        let (letter, code) = match self {
            Self::Cut => ("x", Code::KeyX),
            Self::Copy => ("c", Code::KeyC),
            Self::Paste => ("v", Code::KeyV),
            Self::Delete => ("", Code::Delete),
            Self::SelectAll => ("a", Code::KeyA),
        };
        let (key, modifiers) = if letter.is_empty() {
            (Key::Named(Named::Delete), Modifiers::empty())
        } else {
            (Key::Character(letter.into()), Modifiers::CTRL)
        };
        let physical_key = Physical::Code(code);
        let location = keyboard::Location::Standard;
        [
            Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: key.clone(),
                modified_key: key.clone(),
                physical_key,
                location,
                modifiers,
                text: None,
                repeat: false,
            }),
            Event::Keyboard(keyboard::Event::KeyReleased {
                key: key.clone(),
                modified_key: key,
                physical_key,
                location,
                modifiers,
            }),
            Event::Keyboard(keyboard::Event::ModifiersChanged(previous)),
        ]
    }
}

struct MenuEntry {
    cmd: Option<Command>,
    label: Vec<u16>,
    accel: Vec<u16>,
    mnemonic: Option<char>,
    enabled: bool,
    separator: bool,
}

fn menu_entries(selected: bool, paste: bool) -> Vec<MenuEntry> {
    let entry = |cmd, label: &str, accel: &str, mnemonic, enabled| MenuEntry {
        cmd: Some(cmd),
        label: label.encode_utf16().collect(),
        accel: accel.encode_utf16().collect(),
        mnemonic: Some(mnemonic),
        enabled,
        separator: false,
    };
    vec![
        entry(Command::Cut, "&Cut", "Ctrl+X", 'c', selected),
        entry(Command::Copy, "C&opy", "Ctrl+C", 'o', selected),
        entry(Command::Paste, "&Paste", "Ctrl+V", 'p', paste),
        entry(Command::Delete, "&Delete", "Del", 'd', selected),
        MenuEntry {
            cmd: None,
            label: vec![],
            accel: vec![],
            mnemonic: None,
            enabled: false,
            separator: true,
        },
        entry(Command::SelectAll, "Select &All", "Ctrl+A", 'a', true),
    ]
}

#[cfg(test)]
#[path = "text_menu/dark_menu_tests.rs"]
mod dark_menu_tests;
