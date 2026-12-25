use std::{cell::Cell, mem::size_of, ptr::null_mut};

mod caption;
pub mod placement;
pub use caption::HEIGHT as HEIGHT_DIP;
pub const WIDTH_DIP: i32 = 144;
pub const MIN_WIDTH: i32 = 640;
pub const MIN_HEIGHT: i32 = 460;

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Dwm::{
        DwmDefWindowProc, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_CAPTION_COLOR,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
    },
    UI::{
        Controls::MARGINS,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowRect, IsIconic, IsZoomed, PostMessageW, SetWindowPos, HTTOP, HTTOPLEFT,
            HTTOPRIGHT, MINMAXINFO, NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CXSIZEFRAME,
            SM_CYSIZEFRAME, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
            WM_CLOSE, WM_DPICHANGED, WM_DWMCOMPOSITIONCHANGED, WM_GETMINMAXINFO,
            WM_GETTITLEBARINFOEX, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
            WM_NCMOUSELEAVE, WM_SHOWWINDOW, WM_SIZE,
        },
    },
};

const FRAME_ID: usize = 1;
const TOP_RESIZE: i32 = 4;

thread_local! {
    static SHIFT_CLOSE: Cell<HWND> = const { Cell::new(null_mut()) };
}

unsafe fn post_shift_close(root: HWND) {
    SHIFT_CLOSE.set(root);
    if PostMessageW(root, WM_CLOSE, 0, 0) == 0 {
        SHIFT_CLOSE.set(null_mut());
    }
}

pub fn take_shift_close(root: HWND) -> bool {
    if SHIFT_CLOSE.get() != root {
        return false;
    }
    SHIFT_CLOSE.set(null_mut());
    true
}

/// # Safety
/// The caller owns the window on the current UI thread.
pub unsafe fn integrated(root: HWND) -> bool {
    frame_data(root).is_some()
}

unsafe fn frame_data(root: HWND) -> Option<usize> {
    let mut data = 0;
    (GetWindowSubclass(root, Some(frame_proc), FRAME_ID, &mut data) != 0).then_some(data)
}

/// Update the draggable toolbar insets in logical units.
///
/// # Safety
/// The caller owns the window on the current UI thread.
pub unsafe fn set_insets(root: HWND, insets: (i32, i32)) {
    // SAFETY: Caller guarantees `root` belongs to the current UI thread.
    if let Some(frame) = unsafe { frame_data(root) } {
        // SAFETY: `frame` was stored by `SetWindowSubclass` on `root` and stays valid until `WM_NCDESTROY`.
        unsafe {
            caption::Frame::borrow(frame).insets.set(insets);
        }
    }
}

/// # Safety
/// The caller owns the window on the current UI thread.
pub unsafe fn set_appearance(root: HWND, [r, g, b]: [u8; 3], dark: bool) {
    // SAFETY: Caller guarantees `root` belongs to the current UI thread.
    let Some(frame) = (unsafe { frame_data(root) }) else {
        return;
    };
    let color = u32::from_le_bytes([r, g, b, 0]);
    // SAFETY: `frame` was stored by `SetWindowSubclass` on `root` and stays valid until `WM_NCDESTROY`.
    unsafe {
        caption::Frame::borrow(frame).set_appearance(color, dark);
    }
    let dark_flag = i32::from(dark);
    // SAFETY: `root` is a live `HWND` on this thread, and `dark_flag` and `color` are aligned
    // stack scalars matching the byte sizes passed to `DwmSetWindowAttribute`.
    unsafe {
        DwmSetWindowAttribute(
            root,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark_flag as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        DwmSetWindowAttribute(
            root,
            DWMWA_CAPTION_COLOR as u32,
            (&color as *const u32).cast(),
            size_of::<u32>() as u32,
        );
    }
}

/// The two insets delimit the draggable part of the toolbar in logical units.
///
/// # Safety
/// The window must belong to the current UI thread.
pub unsafe fn attach(root: HWND, insets: (i32, i32)) -> bool {
    if root.is_null() || integrated(root) {
        return false;
    }
    let Some(frame) = caption::Frame::create(root, insets) else {
        return false;
    };
    if SetWindowSubclass(root, Some(frame_proc), FRAME_ID, frame) == 0 {
        caption::Frame::destroy(frame);
        return false;
    }
    // Keep the normal border and shadow. Extending glass over the client would
    // also paint DWM's old caption buttons over the new ones.
    DwmExtendFrameIntoClientArea(root, &MARGINS::default());
    SetWindowPos(
        root,
        null_mut(),
        0,
        0,
        0,
        0,
        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
    );
    layout(root, caption::Frame::borrow(frame));
    true
}

unsafe fn pixels(root: HWND, logical: i32) -> i32 {
    let dpi = GetDpiForWindow(root).max(96) as i32;
    (logical * dpi + 48) / 96
}

unsafe fn handle_nchittest(root: HWND, lparam: LPARAM, frame: usize) -> Option<LRESULT> {
    if IsZoomed(root) == 0 {
        let mut bounds = RECT::default();
        let x = lparam as i16 as i32;
        let y = (lparam >> 16) as i16 as i32;
        let edge = pixels(root, TOP_RESIZE);
        if GetWindowRect(root, &mut bounds) != 0 && (bounds.top..bounds.top + edge).contains(&y) {
            let corner = pixels(root, 12);
            return Some(if x < bounds.left + corner {
                HTTOPLEFT as LRESULT
            } else if x >= bounds.right - corner {
                HTTOPRIGHT as LRESULT
            } else {
                HTTOP as LRESULT
            });
        }
    }
    let caption = caption::Frame::borrow(frame);
    if let Some(hit) = caption.hit_test(root, lparam) {
        return Some(hit as LRESULT);
    }
    use windows_sys::Win32::{
        Graphics::Gdi::ScreenToClient,
        UI::WindowsAndMessaging::{GetClientRect, HTCAPTION, HTCLIENT},
    };
    let mut p = POINT {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    };
    let mut rect = RECT::default();
    if ScreenToClient(root, &mut p) != 0 && GetClientRect(root, &mut rect) != 0 {
        let (left, right) = caption.insets.get();
        if (0..rect.right).contains(&p.x) && (0..pixels(root, HEIGHT_DIP)).contains(&p.y) {
            return Some(
                if in_caption_drag_strip(
                    p.x,
                    p.y,
                    rect.right,
                    pixels(root, HEIGHT_DIP),
                    pixels(root, left),
                    pixels(root, right + WIDTH_DIP),
                ) {
                    HTCAPTION as LRESULT
                } else {
                    HTCLIENT as LRESULT
                },
            );
        }
    }
    None
}

unsafe extern "system" fn frame_proc(
    root: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    frame: usize,
) -> LRESULT {
    match msg {
        WM_GETMINMAXINFO if lparam != 0 => {
            let result = DefSubclassProc(root, msg, wparam, lparam);
            let track = &mut (*(lparam as *mut MINMAXINFO)).ptMinTrackSize;
            track.x = track.x.max(pixels(root, MIN_WIDTH));
            track.y = track.y.max(pixels(root, MIN_HEIGHT));
            return result;
        }
        WM_NCCALCSIZE if lparam != 0 => {
            // The first RECT has the same layout in both documented forms of WM_NCCALCSIZE.
            let rect = if wparam == 0 {
                lparam as *mut RECT
            } else {
                &mut (*(lparam as *mut NCCALCSIZE_PARAMS)).rgrc[0]
            };
            // Keep the resize borders outside the client. The maximized top resize
            // border is off-screen, so move the toolbar to the visible client edge.
            let dpi = GetDpiForWindow(root).max(96);
            let border = GetSystemMetricsForDpi(SM_CXSIZEFRAME, dpi)
                + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            (*rect).left += border;
            (*rect).right -= border;
            (*rect).bottom -= border;
            if IsZoomed(root) != 0 {
                (*rect).top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi)
                    + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            }
            return 0;
        }
        WM_NCHITTEST => {
            if let Some(hit) = handle_nchittest(root, lparam, frame) {
                return hit;
            }
        }
        WM_NCDESTROY => {
            take_shift_close(root);
            RemoveWindowSubclass(root, Some(frame_proc), id);
            caption::Frame::destroy(frame);
            return DefSubclassProc(root, msg, wparam, lparam);
        }
        _ => {}
    }
    let caption = caption::Frame::borrow(frame);
    if let Some(result) = caption.window_message(root, msg, wparam, lparam) {
        return result;
    }
    if matches!(msg, WM_NCMOUSELEAVE | WM_NCACTIVATE) {
        let mut result = 0;
        DwmDefWindowProc(root, msg, wparam, lparam, &mut result);
    }
    // Suppress DefWindowProc's classic non-client caption repaint on activation changes.
    let def_lparam = if msg == WM_NCACTIVATE && IsIconic(root) == 0 {
        -1
    } else {
        lparam
    };
    let result = DefSubclassProc(root, msg, wparam, def_lparam);
    match msg {
        WM_SIZE | WM_SHOWWINDOW => layout(root, caption::Frame::borrow(frame)),
        WM_GETTITLEBARINFOEX => caption::Frame::borrow(frame).update_title_bar_info(root, lparam),
        WM_DPICHANGED | WM_DWMCOMPOSITIONCHANGED => {
            layout(root, caption::Frame::borrow(frame));
        }
        _ => {}
    }
    result
}

unsafe fn layout(root: HWND, caption: &caption::Frame) {
    if IsIconic(root) != 0 {
        return;
    }
    caption.layout(root);
}

/// Announce keyboard focus changes to connected Windows accessibility clients.
///
/// # Safety
/// The caller owns the live window on this UI thread.
pub unsafe fn announce(root: HWND, text: &str) {
    use windows::{core::BSTR, Win32::UI::Accessibility::*};
    if !UiaClientsAreListening().as_bool() {
        return;
    }
    if let Ok(provider) = UiaHostProviderFromHwnd(windows::Win32::Foundation::HWND(root)) {
        drop(UiaRaiseNotificationEvent(
            &provider,
            NotificationKind_ActionCompleted,
            NotificationProcessing_MostRecent,
            &BSTR::from(text),
            &BSTR::from("Dawkly.Focus"),
        ));
    }
}

fn in_caption_drag_strip(
    x: i32,
    y: i32,
    right: i32,
    height_px: i32,
    left_inset_px: i32,
    right_inset_px: i32,
) -> bool {
    (0..right).contains(&x)
        && (0..height_px).contains(&y)
        && (left_inset_px..right - right_inset_px).contains(&x)
}

#[cfg(test)]
mod tests {
    use super::in_caption_drag_strip;

    #[test]
    fn caption_drag_strip_respects_dynamic_insets() {
        // Timetable view insets (252, 108) + 144 caption width => right reserve 252
        assert!(!in_caption_drag_strip(100, 16, 1000, 38, 252, 252));
        assert!(in_caption_drag_strip(300, 16, 1000, 38, 252, 252));
        // Settings view insets (0, 108) + 144 caption width => left 0 is draggable
        assert!(in_caption_drag_strip(100, 16, 1000, 38, 0, 252));
        assert!(!in_caption_drag_strip(800, 16, 1000, 38, 0, 252));
        assert!(!in_caption_drag_strip(100, 40, 1000, 38, 0, 252));
    }
}
