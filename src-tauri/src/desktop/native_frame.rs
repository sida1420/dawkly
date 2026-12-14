use std::{cell::Cell, mem::size_of, ptr::null_mut};

mod caption;
pub use caption::HEIGHT as HEIGHT_DIP;

use tauri::WebviewWindow;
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

pub fn install(window: &WebviewWindow) -> tauri::Result<()> {
    let root = window.hwnd()?.0 as usize;
    window.with_webview(move |webview| {
        let mut container = Default::default();
        // The controller and both HWNDs belong to the GUI thread running this callback.
        if unsafe { webview.controller().ParentWindow(&mut container) }.is_ok() {
            unsafe { attach(root as HWND, container.0) };
        }
    })
}

pub fn is_integrated(window: &WebviewWindow) -> bool {
    window
        .hwnd()
        .is_ok_and(|handle| unsafe { frame_data(handle.0).is_some() })
}

unsafe fn frame_data(root: HWND) -> Option<usize> {
    let mut data = 0;
    (GetWindowSubclass(root, Some(frame_proc), FRAME_ID, &mut data) != 0).then_some(data)
}

pub fn show_system_menu(window: &WebviewWindow) {
    let Ok(root) = window.hwnd() else { return };
    if !is_integrated(window) {
        return;
    }

    // Use this HWND’s standard menu, including Windows’ current enabled commands.
    unsafe {
        let menu = GetSystemMenu(root.0, 0);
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
            root.0,
            null_mut(),
        );
        if command != 0 {
            PostMessageW(root.0, WM_SYSCOMMAND, command as WPARAM, 0);
        }
    }
}

pub fn set_appearance(
    window: &WebviewWindow,
    [r, g, b]: [u8; 3],
    dark: bool,
    theme: Option<tauri::Theme>,
) {
    let Ok(root) = window.hwnd() else { return };
    let Some(frame) = (unsafe { frame_data(root.0) }) else {
        return;
    };
    let color = u32::from_le_bytes([r, g, b, 0]);
    unsafe {
        caption::Frame::borrow(frame).set_appearance(color, dark);
    }
    let dark_flag = i32::from(dark);
    let _ = window.set_theme(theme);
    let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
    unsafe {
        DwmSetWindowAttribute(
            root.0,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark_flag as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        DwmSetWindowAttribute(
            root.0,
            DWMWA_CAPTION_COLOR as u32,
            (&color as *const u32).cast(),
            size_of::<u32>() as u32,
        );
    }
}

unsafe fn attach(root: HWND, container: HWND) {
    if root.is_null() || container.is_null() || root == container {
        return;
    }
    let Some(frame) = caption::Frame::create(root, container) else {
        return;
    };
    if SetWindowSubclass(root, Some(frame_proc), FRAME_ID, frame) == 0 {
        caption::Frame::destroy(frame);
        return;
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
            track.x = track.x.max(pixels(root, super::MIN_WIDTH));
            track.y = track.y.max(pixels(root, super::MIN_HEIGHT));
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
            if let Some(hit) = caption::Frame::borrow(frame).hit_test(root, lparam) {
                return hit as LRESULT;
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
    let result = DefSubclassProc(root, msg, wparam, lparam);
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
