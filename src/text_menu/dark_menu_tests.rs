use super::*;
use iced::{mouse, Font, Pixels, Point, Size};
use windows_sys::Win32::UI::WindowsAndMessaging::MF_SEPARATOR;

#[derive(Default)]
struct MockClipboard {
    standard: String,
    writes: Vec<(clipboard::Kind, String)>,
}

impl Clipboard for MockClipboard {
    fn read(&self, kind: clipboard::Kind) -> Option<String> {
        (kind == clipboard::Kind::Standard && !self.standard.is_empty())
            .then(|| self.standard.clone())
    }
    fn write(&mut self, kind: clipboard::Kind, contents: String) {
        if kind == clipboard::Kind::Standard {
            self.standard = contents.clone();
        }
        self.writes.push((kind, contents));
    }
}

#[test]
fn dark_and_light_text_menu_colors_and_commands_work() {
    let dark = crate::style::colors(true);
    let light = crate::style::colors(false);
    assert_ne!(colorref(dark.surface), colorref(light.surface));
    assert_ne!(colorref(dark.text), colorref(light.text));

    let entries = menu_entries(true, false);
    assert!(
        entries[0].enabled && !entries[2].enabled && entries[4].separator && entries[5].enabled
    );
    assert_ne!(item_flags(&entries[4]) & MF_SEPARATOR, 0);
    assert_eq!(item_flags(&entries[0]) & MF_SEPARATOR, 0);

    let mut renderer = Renderer::new(Font::default(), Pixels(14.));
    let mut ui = iced_runtime::UserInterface::build(
        input(text_input("", "hello")),
        Size::new(200., 40.),
        Default::default(),
        &mut renderer,
    );
    let theme = crate::style::theme(true);
    ui.draw(
        &mut renderer,
        &theme,
        &renderer::Style {
            text_color: theme.palette().text,
        },
        mouse::Cursor::Unavailable,
    );
    let mut clip = MockClipboard::default();
    let mut msgs = Vec::new();
    let pt = Point::new(40., 20.);
    let _ = ui.update(
        &[
            Event::Mouse(mouse::Event::CursorMoved { position: pt }),
            Event::Mouse(mouse::Event::ButtonPressed(Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(Button::Left)),
        ],
        mouse::Cursor::Available(pt),
        &mut renderer,
        &mut clip,
        &mut msgs,
    );
    let _ = ui.update(
        &Command::SelectAll.events(Modifiers::empty()),
        mouse::Cursor::Available(pt),
        &mut renderer,
        &mut clip,
        &mut msgs,
    );
    let _ = ui.update(
        &Command::Copy.events(Modifiers::empty()),
        mouse::Cursor::Available(pt),
        &mut renderer,
        &mut clip,
        &mut msgs,
    );
    assert_eq!(clip.standard, "hello");
    assert_eq!(
        clip.writes,
        vec![(clipboard::Kind::Standard, "hello".into())]
    );
}

#[test]
fn editor_key_binding_supports_windows_word_delete_and_clipboard_keys() {
    use text_editor::{Binding, KeyPress, Motion, Status};
    let press = |named: Named, modifiers: Modifiers| KeyPress {
        key: Key::Named(named),
        modified_key: Key::Named(named),
        physical_key: Physical::Code(Code::Backspace),
        modifiers,
        text: None,
        status: Status::Focused { is_hovered: false },
    };
    assert!(matches!(
        editor_key_binding(press(Named::Backspace, Modifiers::CTRL), false),
        Some(Binding::Sequence(ref seq))
            if matches!(seq.as_slice(), [Binding::Select(Motion::WordLeft), Binding::Backspace])
    ));
    assert!(matches!(
        editor_key_binding(press(Named::Backspace, Modifiers::CTRL), true),
        Some(Binding::Backspace)
    ));
    assert!(matches!(
        editor_key_binding(press(Named::Delete, Modifiers::CTRL), false),
        Some(Binding::Sequence(ref seq))
            if matches!(seq.as_slice(), [Binding::Select(Motion::WordRight), Binding::Delete])
    ));
    assert!(matches!(
        editor_key_binding(press(Named::Delete, Modifiers::CTRL), true),
        Some(Binding::Delete)
    ));
    assert!(matches!(
        editor_key_binding(press(Named::Insert, Modifiers::CTRL), false),
        Some(Binding::Copy)
    ));
    assert!(matches!(
        editor_key_binding(press(Named::Insert, Modifiers::SHIFT), false),
        Some(Binding::Paste)
    ));
    assert!(matches!(
        editor_key_binding(press(Named::Delete, Modifiers::SHIFT), false),
        Some(Binding::Cut)
    ));
    assert!(!matches!(
        editor_key_binding(
            press(Named::Insert, Modifiers::ALT | Modifiers::SHIFT),
            false
        ),
        Some(Binding::Paste | Binding::Cut)
    ));
    assert!(!matches!(
        editor_key_binding(
            press(Named::Delete, Modifiers::ALT | Modifiers::SHIFT),
            false
        ),
        Some(Binding::Paste | Binding::Cut)
    ));
}
