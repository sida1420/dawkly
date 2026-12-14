use iced::Point;
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::{GetKeyState, VK_SHIFT},
    },
};
pub fn shift_down() -> bool {
    // Read the state of Shift when the user's close request is processed.
    unsafe { GetKeyState(VK_SHIFT as i32) < 0 }
}
pub fn popup_position(p: Point) -> Point {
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
            return p;
        }
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) < 0 {
            dx = 96;
            dy = 96;
        }
    }
    let area = info.rcWork;
    let sx = dx as f32 / 96.;
    let sy = dy as f32 / 96.;
    Point::new(
        (p.x / sx - 230.)
            .min(area.right as f32 / sx - 230.)
            .max(area.left as f32 / sx),
        (p.y / sy - 218.)
            .min(area.bottom as f32 / sy - 210.)
            .max(area.top as f32 / sy),
    )
}
