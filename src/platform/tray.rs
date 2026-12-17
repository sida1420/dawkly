use crate::Message;
use iced::{futures::channel::mpsc, Point};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
pub fn events() -> impl iced::futures::Stream<Item = Message> {
    let (tx, rx) = mpsc::unbounded();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button,
            button_state: MouseButtonState::Up,
            position,
            ..
        } = event
        {
            let _ = tx.unbounded_send(match button {
                MouseButton::Left => Message::Open,
                MouseButton::Right => {
                    Message::Popup(Point::new(position.x as f32, position.y as f32))
                }
                _ => return,
            });
        }
    }));
    rx
}
pub fn icon() -> Option<TrayIcon> {
    let image =
        tray_icon::Icon::from_rgba(include_bytes!("../../assets/icon.rgba").to_vec(), 32, 32)
            .ok()?;
    TrayIconBuilder::new()
        .with_icon(image)
        .with_tooltip("Dawkly")
        .build()
        .ok()
}

// Clip the actual native window, including its mouse hit area. Painting a
// rounded background alone leaves the software surface's corners opaque.
pub const RADIUS: f32 = 8.;
pub const ACTION_HEIGHT: u16 = 29;
pub const FLYOUT_OVERLAP: f32 = 4.;
pub const FLYOUT_HEIGHT: u16 = 3 * ACTION_HEIGHT + 2 * 4;
pub const MENU_HEIGHT: u16 = 3 * ACTION_HEIGHT + 2 * 3 + 2 * 5;

pub fn shape(id: iced::window::Id, height: f32, expanded: bool, left: bool) -> iced::Task<Message> {
    use iced::window::{self, raw_window_handle::RawWindowHandle};
    use windows_sys::Win32::Graphics::Gdi::{
        CombineRgn, CreateRoundRectRgn, DeleteObject, SetWindowRgn, RGN_OR,
    };
    use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
    window::run(id, move |window| {
        let Ok(RawWindowHandle::Win32(raw)) = window.window_handle().map(|h| h.as_raw()) else {
            return;
        };
        let hwnd = raw.hwnd.get() as _;
        // All handles are scoped to this window-thread callback. Windows owns
        // the combined region only after SetWindowRgn succeeds.
        unsafe {
            let scale = GetDpiForWindow(hwnd) as f32 / 96.;
            if scale <= 0. {
                return;
            }
            let px = |v: f32| (v * scale).round() as i32;
            let main = iced::Size::new(super::TRAY_WIDTH, height);
            let extra = if expanded { super::MUTE_WIDTH } else { 0. };
            let x = if left { extra } else { 0. };
            let round = |x: f32, y: f32, right: f32| {
                CreateRoundRectRgn(
                    px(x),
                    px(y),
                    px(right) + 1,
                    px(main.height) + 1,
                    px(2. * RADIUS),
                    px(2. * RADIUS),
                )
            };
            let region = round(x, 0., x + main.width);
            if region.is_null() {
                return;
            }
            if expanded {
                let start = if left {
                    0.
                } else {
                    main.width - FLYOUT_OVERLAP
                };
                let flyout = round(
                    start,
                    main.height - f32::from(FLYOUT_HEIGHT),
                    start + extra + FLYOUT_OVERLAP,
                );
                if !flyout.is_null() {
                    CombineRgn(region, region, flyout, RGN_OR);
                    DeleteObject(flyout);
                }
            }
            if SetWindowRgn(hwnd, region, 1) == 0 {
                DeleteObject(region);
            }
        }
    })
    .discard()
}

// A click in the hidden-icons panel belongs to Explorer. Keep that panel
// active until the user actually interacts with the popup.
pub fn overflow_at(p: Point) -> Option<isize> {
    use windows_sys::Win32::{Foundation::POINT, UI::WindowsAndMessaging::*};
    unsafe {
        let root = GetAncestor(
            WindowFromPoint(POINT {
                x: p.x as i32,
                y: p.y as i32,
            }),
            GA_ROOT,
        );
        let mut buf = [0u16; 96];
        let n = GetClassNameW(root, buf.as_mut_ptr(), buf.len() as i32);
        match String::from_utf16_lossy(&buf[..n as usize]).as_str() {
            "TopLevelWindowForOverflowXamlIsland" | "NotifyIconOverflowWindow" => {
                Some(root as isize)
            }
            _ => None,
        }
    }
}

pub fn overflow_visible(handle: isize) -> bool {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(handle as _) != 0 }
}

pub fn show(id: iced::window::Id, passive: bool) -> iced::Task<Message> {
    use iced::window::{self, raw_window_handle::RawWindowHandle};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    window::run(id, move |window| {
        if let Ok(RawWindowHandle::Win32(raw)) = window.window_handle().map(|h| h.as_raw()) {
            let hwnd = raw.hwnd.get() as _;
            unsafe {
                // This is a transient tool window. It has no taskbar button or minimized caption.
                let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
                SetWindowLongW(
                    hwnd,
                    GWL_STYLE,
                    ((style
                        & !(WS_MINIMIZEBOX
                            | WS_MAXIMIZEBOX
                            | WS_CAPTION
                            | WS_THICKFRAME
                            | WS_SYSMENU))
                        | WS_POPUP) as i32,
                );
                let ex = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
                SetWindowLongW(
                    hwnd,
                    GWL_EXSTYLE,
                    ((ex & !(WS_EX_APPWINDOW | WS_EX_WINDOWEDGE)) | WS_EX_TOOLWINDOW) as i32,
                );
                // Flush the cached non-client frame before showing so activation cannot paint a classic caption bar.
                SetWindowPos(
                    hwnd,
                    std::ptr::null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                );
                ShowWindow(hwnd, if passive { SW_SHOWNOACTIVATE } else { SW_SHOW });
            }
        }
    })
    .discard()
}
