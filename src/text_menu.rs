//! Native text commands are delivered only to the clicked Iced field.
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

struct Field<'a> {
    inner: Element<'a, Message>,
    content: Option<&'a text_editor::Content>,
}

#[derive(Default)]
struct State {
    pressed: bool,
    modifiers: Modifiers,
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
                    if let Some(command) = popup(selected, paste) {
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

fn popup(selected: bool, paste: bool) -> Option<Command> {
    use windows_sys::Win32::UI::{
        Input::KeyboardAndMouse::GetActiveWindow, WindowsAndMessaging::*,
    };
    let items = [
        (Command::Cut, "&Cut\tCtrl+X", selected),
        (Command::Copy, "C&opy\tCtrl+C", selected),
        (Command::Paste, "&Paste\tCtrl+V", paste),
        (Command::Delete, "&Delete\tDel", selected),
        (Command::SelectAll, "Select &All\tCtrl+A", true),
    ];
    // SAFETY: the active window belongs to this thread. The menu owns copies
    // of the labels and is destroyed immediately after the modal call returns.
    unsafe {
        let owner = GetActiveWindow();
        let mut point = Default::default();
        if owner.is_null() || GetCursorPos(&mut point) == 0 {
            return None;
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (i, (cmd, label, enabled)) in items.iter().enumerate() {
            if matches!(cmd, Command::SelectAll) {
                AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            }
            let label: Vec<_> = label.encode_utf16().chain([0]).collect();
            AppendMenuW(
                menu,
                if *enabled { MF_STRING } else { MF_GRAYED },
                i + 1,
                label.as_ptr(),
            );
        }
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            owner,
            std::ptr::null(),
        );
        DestroyMenu(menu);
        items.get(id.checked_sub(1)? as usize).map(|item| item.0)
    }
}
