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
                    if let Some(command) = popup(selected, paste, state.is_dark.get()) {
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

fn colorref(color: iced::Color) -> u32 {
    let [r, g, b, _] = color.into_rgba8();
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

struct MenuContext {
    entries: Vec<MenuEntry>,
    dark: bool,
    dpi: i32,
    owner: windows_sys::Win32::Foundation::HWND,
    bg_brush: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    soft_brush: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    line_brush: windows_sys::Win32::Graphics::Gdi::HBRUSH,
    font: windows_sys::Win32::Graphics::Gdi::HFONT,
}

impl MenuContext {
    fn px(&self, logical: i32) -> i32 {
        (logical * self.dpi + 48) / 96
    }
}

unsafe fn draw_text(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    text: &[u16],
    rc: &mut windows_sys::Win32::Foundation::RECT,
    flags: u32,
) {
    windows_sys::Win32::Graphics::Gdi::DrawTextW(hdc, text.as_ptr(), text.len() as i32, rc, flags);
}

unsafe fn text_width(
    hdc: windows_sys::Win32::Graphics::Gdi::HDC,
    text: &[u16],
    flags: u32,
) -> i32 {
    let mut rc = windows_sys::Win32::Foundation::RECT::default();
    draw_text(
        hdc,
        text,
        &mut rc,
        flags
            | windows_sys::Win32::Graphics::Gdi::DT_CALCRECT
            | windows_sys::Win32::Graphics::Gdi::DT_SINGLELINE,
    );
    rc.right - rc.left
}

unsafe extern "system" fn menu_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
    _id: usize,
    data: usize,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::Gdi::*,
        UI::{
            Controls::{
                DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_NOACCEL,
                ODS_SELECTED, ODT_MENU,
            },
            Shell::DefSubclassProc,
            WindowsAndMessaging::{MNC_EXECUTE, WM_DRAWITEM, WM_MEASUREITEM, WM_MENUCHAR},
        },
    };
    let ctx = &*(data as *const MenuContext);
    match msg {
        WM_MEASUREITEM if lparam != 0 => {
            let mis = &mut *(lparam as *mut MEASUREITEMSTRUCT);
            if mis.CtlType == ODT_MENU {
                if let Some(entry) = ctx.entries.get(mis.itemData) {
                    if entry.separator {
                        mis.itemWidth = ctx.px(180) as u32;
                        mis.itemHeight = ctx.px(9) as u32;
                    } else {
                        let hdc = GetDC(ctx.owner);
                        let old = if !hdc.is_null() && !ctx.font.is_null() {
                            SelectObject(hdc, ctx.font)
                        } else {
                            std::ptr::null_mut()
                        };
                        let mut label_w = ctx.px(70);
                        let mut accel_w = ctx.px(44);
                        if !hdc.is_null() {
                            label_w = text_width(hdc, &entry.label, 0);
                            accel_w = text_width(hdc, &entry.accel, DT_NOPREFIX);
                            if !old.is_null() {
                                SelectObject(hdc, old);
                            }
                            ReleaseDC(ctx.owner, hdc);
                        }
                        mis.itemWidth =
                            (ctx.px(12) + label_w + ctx.px(24) + accel_w + ctx.px(12))
                                .max(ctx.px(180)) as u32;
                        mis.itemHeight = ctx.px(28) as u32;
                    }
                    return 1;
                }
            }
        }
        WM_DRAWITEM if lparam != 0 => {
            let dis = &*(lparam as *mut DRAWITEMSTRUCT);
            if dis.CtlType == ODT_MENU {
                if let Some(entry) = ctx.entries.get(dis.itemData) {
                    let colors = crate::style::colors(ctx.dark);
                    let hdc = dis.hDC;
                    let rc = dis.rcItem;
                    FillRect(hdc, &rc, ctx.bg_brush);
                    if entry.separator {
                        let y = (rc.top + rc.bottom) / 2;
                        let line = RECT {
                            left: rc.left + ctx.px(8),
                            top: y,
                            right: rc.right - ctx.px(8),
                            bottom: y + ctx.px(1).max(1),
                        };
                        FillRect(hdc, &line, ctx.line_brush);
                        return 1;
                    }
                    let selected = (dis.itemState & ODS_SELECTED) != 0;
                    let disabled = (dis.itemState & (ODS_GRAYED | ODS_DISABLED)) != 0;
                    let no_accel = (dis.itemState & ODS_NOACCEL) != 0;
                    if selected && !disabled {
                        let highlight = RECT {
                            left: rc.left + ctx.px(3),
                            top: rc.top + ctx.px(2),
                            right: rc.right - ctx.px(3),
                            bottom: rc.bottom - ctx.px(2),
                        };
                        FillRect(hdc, &highlight, ctx.soft_brush);
                    }
                    let old_font = if !ctx.font.is_null() {
                        SelectObject(hdc, ctx.font)
                    } else {
                        std::ptr::null_mut()
                    };
                    let old_bk = SetBkMode(hdc, TRANSPARENT as i32);
                    let text_color = if disabled {
                        colors.quiet
                    } else if selected {
                        colors.accent_ink
                    } else {
                        colors.text
                    };
                    SetTextColor(hdc, colorref(text_color));
                    let mut text_rc = RECT {
                        left: rc.left + ctx.px(12),
                        top: rc.top,
                        right: rc.right - ctx.px(12),
                        bottom: rc.bottom,
                    };
                    let prefix_flag = if no_accel { DT_HIDEPREFIX } else { 0 };
                    draw_text(
                        hdc,
                        &entry.label,
                        &mut text_rc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | prefix_flag,
                    );
                    SetTextColor(
                        hdc,
                        colorref(if disabled || !selected {
                            colors.quiet
                        } else {
                            colors.accent_ink
                        }),
                    );
                    draw_text(
                        hdc,
                        &entry.accel,
                        &mut text_rc,
                        DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    SetBkMode(hdc, old_bk);
                    if !old_font.is_null() {
                        SelectObject(hdc, old_font);
                    }
                    return 1;
                }
            }
        }
        WM_MENUCHAR => {
            if let Some(ch) = char::from_u32((wparam & 0xFFFF) as u32)
                .map(|c| c.to_ascii_lowercase())
            {
                if let Some((pos, _)) = ctx
                    .entries
                    .iter()
                    .enumerate()
                    .find(|(_, e)| !e.separator && e.enabled && e.mnemonic == Some(ch))
                {
                    return ((MNC_EXECUTE as isize) << 16) | (pos as isize);
                }
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

fn popup(selected: bool, paste: bool, dark: bool) -> Option<Command> {
    use windows_sys::Win32::{
        Graphics::Gdi::*,
        UI::{
            HiDpi::GetDpiForWindow,
            Input::KeyboardAndMouse::GetActiveWindow,
            Shell::{RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::*,
        },
    };
    const MENU_SUBCLASS_ID: usize = 0x4441_574B;
    let entries = menu_entries(selected, paste);
    let colors = crate::style::colors(dark);
    // SAFETY: the active window belongs to this thread. MenuContext and GDI
    // handles outlive TrackPopupMenu and DestroyMenu before being freed.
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
        let dpi = (GetDpiForWindow(owner) as i32).max(96);
        let bg_brush = CreateSolidBrush(colorref(colors.surface));
        let soft_brush = CreateSolidBrush(colorref(colors.soft));
        let line_brush = CreateSolidBrush(colorref(colors.line));
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        let font = CreateFontW(
            -((13 * dpi + 48) / 96),
            0,
            0,
            0,
            FW_NORMAL as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET as u32,
            OUT_DEFAULT_PRECIS as u32,
            CLIP_DEFAULT_PRECIS as u32,
            CLEARTYPE_QUALITY as u32,
            DEFAULT_PITCH as u32,
            face.as_ptr(),
        );
        let mi = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            dwStyle: 0,
            cyMax: 0,
            hbrBack: bg_brush,
            dwContextHelpID: 0,
            dwMenuData: 0,
        };
        SetMenuInfo(menu, &mi);
        for (i, entry) in entries.iter().enumerate() {
            let item_id = if entry.separator { 0 } else { i + 1 };
            AppendMenuW(menu, item_flags(entry), item_id, i as *const u16);
        }
        let mut ctx = MenuContext {
            entries,
            dark,
            dpi,
            owner,
            bg_brush,
            soft_brush,
            line_brush,
            font,
        };
        let subclassed = SetWindowSubclass(
            owner,
            Some(menu_proc),
            MENU_SUBCLASS_ID,
            (&mut ctx as *mut MenuContext) as usize,
        ) != 0;
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            owner,
            std::ptr::null(),
        );
        if subclassed {
            RemoveWindowSubclass(owner, Some(menu_proc), MENU_SUBCLASS_ID);
        }
        DestroyMenu(menu);
        DeleteObject(ctx.bg_brush);
        DeleteObject(ctx.soft_brush);
        DeleteObject(ctx.line_brush);
        if !ctx.font.is_null() {
            DeleteObject(ctx.font);
        }
        ctx.entries
            .get(usize::try_from(id - 1).ok()?)
            .and_then(|item| item.cmd)
    }
}

fn item_flags(entry: &MenuEntry) -> u32 {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        MF_DISABLED, MF_GRAYED, MF_OWNERDRAW, MF_SEPARATOR,
    };
    MF_OWNERDRAW
        | if entry.separator {
            MF_SEPARATOR | MF_GRAYED | MF_DISABLED
        } else if !entry.enabled {
            MF_GRAYED | MF_DISABLED
        } else {
            0
        }
}

#[cfg(test)]
#[path = "text_menu/dark_menu_tests.rs"]
mod dark_menu_tests;
