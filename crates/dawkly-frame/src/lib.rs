use std::{cell::Cell, mem::size_of, ptr::null_mut};

mod caption;
pub mod placement;
pub use caption::HEIGHT as HEIGHT_DIP;
pub const WIDTH_DIP: i32 = 144;
pub const MIN_WIDTH: i32 = 640;
pub const MIN_HEIGHT: i32 = 460;

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::{
        Dwm::{
            DwmDefWindowProc, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute,
            DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
        },
        Gdi::{CombineRgn, CreateRectRgn, DeleteObject, SetWindowRgn, RGN_DIFF},
    },
    UI::{
        Controls::MARGINS,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        Shell::{DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetCursorPos, GetSystemMenu, GetWindowRect, IsIconic, IsZoomed, PostMessageW,
            SetWindowPos, TrackPopupMenu, HTTOP, HTTOPLEFT, HTTOPRIGHT, MINMAXINFO,
            NCCALCSIZE_PARAMS, SM_CXPADDEDBORDER, SM_CXSIZEFRAME, SM_CYSIZEFRAME, SWP_FRAMECHANGED,
            SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, TPM_RETURNCMD, TPM_RIGHTBUTTON,
            WM_CLOSE, WM_DPICHANGED, WM_DWMCOMPOSITIONCHANGED, WM_GETMINMAXINFO,
            WM_GETTITLEBARINFOEX, WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
            WM_NCMOUSELEAVE, WM_SHOWWINDOW, WM_SIZE, WM_SYSCOMMAND,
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

/// # Safety
/// The caller owns the window on the current UI thread.
pub unsafe fn show_system_menu(root: HWND) {
    if !integrated(root) {
        return;
    }
    // Use this HWND’s standard menu, including Windows’ current enabled commands.
    unsafe {
        let menu = GetSystemMenu(root, 0);
        let mut cursor = POINT::default();
        if menu.is_null() || GetCursorPos(&mut cursor) == 0 {
            return;
        }

        let command = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            cursor.x,
            cursor.y,
            0,
            root,
            null_mut(),
        );
        if command != 0 {
            PostMessageW(root, WM_SYSCOMMAND, command as WPARAM, 0);
        }
    }
}

/// # Safety
/// The caller owns the window on the current UI thread.
pub unsafe fn set_appearance(root: HWND, [r, g, b]: [u8; 3], dark: bool) {
    let Some(frame) = (unsafe { frame_data(root) }) else {
        return;
    };
    let color = u32::from_le_bytes([r, g, b, 0]);
    unsafe {
        caption::Frame::borrow(frame).set_appearance(color, dark);
    }
    let dark_flag = i32::from(dark);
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

/// Use a child surface for WebView2 or a client toolbar for a directly painted window.
/// The two insets delimit the draggable part of the toolbar in logical units.
///
/// # Safety
/// Both handles must belong to the current UI thread. Pass a null child for a directly painted surface.
pub unsafe fn attach(root: HWND, container: HWND, insets: (i32, i32)) -> bool {
    if root.is_null() || root == container || integrated(root) {
        return false;
    }
    let Some(frame) = caption::Frame::create(root, container, insets) else {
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
            if IsZoomed(root) == 0 {
                let mut bounds = RECT::default();
                let x = lparam as i16 as i32;
                let y = (lparam >> 16) as i16 as i32;
                let edge = pixels(root, TOP_RESIZE);
                if GetWindowRect(root, &mut bounds) != 0
                    && (bounds.top..bounds.top + edge).contains(&y)
                {
                    let corner = pixels(root, 12);
                    return if x < bounds.left + corner {
                        HTTOPLEFT as LRESULT
                    } else if x >= bounds.right - corner {
                        HTTOPRIGHT as LRESULT
                    } else {
                        HTTOP as LRESULT
                    };
                }
            }
            let caption = caption::Frame::borrow(frame);
            if let Some(hit) = caption.hit_test(root, lparam) {
                return hit as LRESULT;
            }
            if caption.webview.is_null() {
                use windows_sys::Win32::{
                    Graphics::Gdi::ScreenToClient,
                    UI::WindowsAndMessaging::{GetClientRect, HTCAPTION, HTCLIENT},
                };
                let mut p = POINT {
                    x: lparam as i16 as i32,
                    y: (lparam >> 16) as i16 as i32,
                };
                let mut rect = RECT::default();
                if ScreenToClient(root, &mut p) != 0
                    && GetClientRect(root, &mut rect) != 0
                    && (0..rect.right).contains(&p.x)
                    && (0..pixels(root, HEIGHT_DIP)).contains(&p.y)
                {
                    let (left, right) = caption.insets;
                    return if (pixels(root, left)..rect.right - pixels(root, right + WIDTH_DIP))
                        .contains(&p.x)
                    {
                        HTCAPTION as LRESULT
                    } else {
                        HTCLIENT as LRESULT
                    };
                }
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
    let container = caption.webview;
    if container.is_null() {
        return;
    }
    let mut child = RECT::default();
    let mut panel = RECT::default();
    if GetWindowRect(caption.panel, &mut panel) == 0 || GetWindowRect(container, &mut child) == 0 {
        return;
    }
    let width = child.right - child.left;
    let height = child.bottom - child.top;
    if width <= 0 || height <= 0 {
        return;
    }
    let left = panel.left - child.left;
    let bottom = panel.bottom - child.top;
    let top_resize = if IsZoomed(root) == 0 {
        pixels(root, TOP_RESIZE)
    } else {
        0
    };
    let webview = CreateRectRgn(0, top_resize.min(height), width, height);
    let caption = CreateRectRgn(left.clamp(0, width), 0, width, bottom.clamp(0, height));
    let installed = !webview.is_null()
        && !caption.is_null()
        && CombineRgn(webview, webview, caption, RGN_DIFF) != 0
        && SetWindowRgn(container, webview, 1) != 0;
    // A successful SetWindowRgn transfers ownership of the region to Windows.
    if !installed && !webview.is_null() {
        DeleteObject(webview);
    }
    if !caption.is_null() {
        DeleteObject(caption);
    }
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
        let _ = UiaRaiseNotificationEvent(
            &provider,
            NotificationKind_ActionCompleted,
            NotificationProcessing_MostRecent,
            &BSTR::from(text),
            &BSTR::from("Dawkly.Focus"),
        );
    }
}
