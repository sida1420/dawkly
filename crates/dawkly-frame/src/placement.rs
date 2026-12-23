//! Windows normal bounds are workspace coordinates, including on secondary monitors.
use std::{io, mem::size_of, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, IsIconic, SetWindowPlacement, SetWindowPos,
        SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOWMAXIMIZED, WINDOWPLACEMENT, WPF_RESTORETOMAXIMIZED,
    },
};

fn usable([left, top, right, bottom]: [i32; 4]) -> bool {
    right.saturating_sub(left) >= super::MIN_WIDTH
        && bottom.saturating_sub(top) >= super::MIN_HEIGHT
}

#[test]
fn rejects_caption_sized_bounds_but_accepts_negative_monitor_coordinates() {
    assert!(!usable([1107, 517, 1306, 551]));
    assert!(!usable([0, 0, 1000, 34]));
    assert!(usable([-640, -460, 0, 0]));
}

/// # Safety
/// The caller owns the live top-level window on this thread.
pub unsafe fn capture(hwnd: HWND) -> Option<([i32; 4], bool)> {
    let mut bounds = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    if GetWindowPlacement(hwnd, &mut bounds) == 0 {
        return None;
    }
    let RECT {
        left,
        top,
        right,
        bottom,
    } = bounds.rcNormalPosition;
    let normal = [left, top, right, bottom];
    let maximized = bounds.showCmd == SW_SHOWMAXIMIZED as u32
        || (IsIconic(hwnd) != 0 && bounds.flags & WPF_RESTORETOMAXIMIZED != 0);
    usable(normal).then_some((normal, maximized))
}

/// Restore normal bounds, with initial visibility chosen by the application.
/// # Safety
/// The caller owns the live top-level window on this thread.
pub unsafe fn restore(hwnd: HWND, normal: [i32; 4], show: i32) -> io::Result<bool> {
    if !usable(normal) {
        return Ok(false);
    }
    let [left, top, right, bottom] = normal;
    let bounds = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: show as u32,
        rcNormalPosition: RECT {
            left,
            top,
            right,
            bottom,
        },
        ..Default::default()
    };
    if SetWindowPlacement(hwnd, &bounds) == 0 {
        return Err(io::Error::last_os_error());
    }
    clamp_to_work_area(hwnd)?;
    Ok(true)
}
fn clamp_to_work_area(hwnd: HWND) -> io::Result<()> {
    // SAFETY: `restore` (the sole caller) guarantees `hwnd` is a live top-level window on this thread.
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut rect = RECT::default();
    // SAFETY: `info.cbSize` is initialized to `size_of::<MONITORINFO>()`, `monitor` comes from
    // `MonitorFromWindow`, and `hwnd` is a live window with stack-allocated output structs.
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0
        // SAFETY: `hwnd` is a live top-level window and `rect` is a valid stack `RECT`.
        || unsafe { GetWindowRect(hwnd, &mut rect) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let work = info.rcWork;
    let width = (rect.right - rect.left).min(work.right - work.left);
    let height = (rect.bottom - rect.top).min(work.bottom - work.top);
    let left = rect.left.clamp(work.left, work.right - width);
    let top = rect.top.clamp(work.top, work.bottom - height);
    if [left, top, left + width, top + height] != [rect.left, rect.top, rect.right, rect.bottom]
        // SAFETY: `hwnd` is a live top-level window on this thread and `SetWindowPos` receives valid coordinates.
        && unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                left,
                top,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
