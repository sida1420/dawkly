pub mod dialog;
pub mod emoji;
pub mod host;
pub mod instance;
mod startup;
pub mod tray;
use iced::Point;
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT},
    },
};
pub fn pointer_in_window(handle: isize, scale: f32) -> Point {
    use windows_sys::Win32::{
        Graphics::Gdi::ScreenToClient, UI::WindowsAndMessaging::GetCursorPos,
    };
    let mut point = POINT::default();
    if handle != 0 {
        // SAFETY: `handle` is non-zero (`HWND`) and `point` is an aligned stack `POINT`
        // passed to synchronous `GetCursorPos` and `ScreenToClient` calls.
        if unsafe { GetCursorPos(&mut point) != 0 && ScreenToClient(handle as _, &mut point) != 0 }
        {
            return Point::new(point.x as f32 / scale, point.y as f32 / scale);
        }
    }
    Point::ORIGIN
}
pub fn shift_down() -> bool {
    // Read the state of Shift when the user's close request is processed.
    // SAFETY: `GetKeyState` takes a valid virtual-key constant and has no pointer preconditions.
    unsafe { GetKeyState(VK_SHIFT as i32) < 0 }
}
pub const TRAY_WIDTH: f32 = 230.;
pub const MUTE_WIDTH: f32 = 148.;
pub fn popup_position(p: Point, size: iced::Size) -> (Point, bool) {
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let (mut dx, mut dy) = (96, 96);
    // The tray sends physical screen coordinates. Iced accepts logical units.
    // SAFETY: `info` has `cbSize` initialized to `size_of::<MONITORINFO>()`, `monitor` is
    // returned by `MonitorFromPoint`, and `dx`/`dy` are valid aligned stack `u32` pointers.
    unsafe {
        let monitor = MonitorFromPoint(
            POINT {
                x: p.x as i32,
                y: p.y as i32,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return (p, false);
        }
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
            dx = 96;
            dy = 96;
        }
    }
    let area = info.rcWork;
    let sx = dx as f32 / 96.;
    let sy = dy as f32 / 96.;
    let base = Point::new(
        (p.x / sx - size.width)
            .min(area.right as f32 / sx - size.width)
            .max(area.left as f32 / sx),
        (p.y / sy - size.height - 8.)
            .min(area.bottom as f32 / sy - size.height)
            .max(area.top as f32 / sy),
    );
    (
        base,
        base.x + size.width + MUTE_WIDTH > area.right as f32 / sx,
    )
}

const PERSONALIZE_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";

pub fn apps_use_light_theme() -> bool {
    windows_registry::CURRENT_USER
        .open(PERSONALIZE_KEY)
        .and_then(|k| k.get_u32("AppsUseLightTheme"))
        .unwrap_or(0)
        != 0
}

pub fn system_theme_events() -> impl iced::futures::Stream<Item = crate::Message> {
    use iced::futures::channel::mpsc;
    use std::ptr::null_mut;
    use windows_sys::{
        core::w,
        Win32::{
            Foundation::ERROR_SUCCESS,
            System::Registry::{
                RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, HKEY, HKEY_CURRENT_USER,
                KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET,
            },
        },
    };

    let (tx, rx) = mpsc::unbounded();
    drop(
        std::thread::Builder::new()
            .name("theme-watch".into())
            .spawn(move || {
                let mut key: HKEY = null_mut();
                let subkey = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes");
                // SAFETY: `subkey` is a static null-terminated UTF-16 string and `key`
                // is a valid aligned stack `HKEY` out-pointer.
                if unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, subkey, 0, KEY_NOTIFY, &mut key) }
                    != ERROR_SUCCESS
                    || key.is_null()
                {
                    return;
                }
                let mut current = apps_use_light_theme();
                // SAFETY: `key` is an open non-null registry handle owned exclusively by this thread.
                while unsafe {
                    RegNotifyChangeKeyValue(key, 1, REG_NOTIFY_CHANGE_LAST_SET, null_mut(), 0)
                } == ERROR_SUCCESS
                {
                    let light = apps_use_light_theme();
                    if light != current {
                        current = light;
                        if tx
                            .unbounded_send(crate::Message::SystemTheme(light))
                            .is_err()
                        {
                            break;
                        }
                    }
                }
                // SAFETY: `key` is an open non-null registry handle owned exclusively by this thread.
                unsafe { RegCloseKey(key) };
            }),
    );
    rx
}

mod notification;
pub use notification::notify;
pub mod links;

#[test]
fn popup_position_clamps_and_flips_left_near_right_edge() {
    let size = iced::Size::new(TRAY_WIDTH, 140.);
    let (pos, left) = popup_position(Point::new(1_000_000., 1_000_000.), size);
    assert!(left && pos.x.is_finite() && pos.y.is_finite());
}
