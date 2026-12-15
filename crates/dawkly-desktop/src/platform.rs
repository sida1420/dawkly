pub mod dialog;
pub mod host;
pub mod instance;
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
    if handle != 0
        && unsafe { GetCursorPos(&mut point) != 0 && ScreenToClient(handle as _, &mut point) != 0 }
    {
        Point::new(point.x as f32 / scale, point.y as f32 / scale)
    } else {
        Point::ORIGIN
    }
}
pub fn shift_down() -> bool {
    // Read the state of Shift when the user's close request is processed.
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

pub fn notify(body: &str, sound: bool, on_click: impl Fn() + Send + 'static) -> Result<(), String> {
    use tauri_winrt_notification::{Sound, Toast};
    Toast::new("com.dawly.timetable.IcedPreview")
        .title("Dawkly · Iced preview")
        .text1(body)
        .on_activated(move |_| {
            on_click();
            Ok(())
        })
        .sound(sound.then_some(Sound::Reminder))
        .show()
        .map_err(|e| e.to_string())
}

pub mod links;
