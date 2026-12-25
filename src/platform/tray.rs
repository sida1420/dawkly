use crate::Message;
use iced::{futures::channel::mpsc, Point};
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
struct TaskbarListener {
    msg: u32,
    tx: mpsc::UnboundedSender<Message>,
}

unsafe extern "system" fn taskbar_proc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> windows_sys::Win32::Foundation::LRESULT {
    use windows_sys::Win32::UI::WindowsAndMessaging::*;
    match msg {
        WM_NCCREATE => {
            let cs = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize);
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_NCDESTROY => {
            let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut TaskbarListener;
            if !ptr.is_null() {
                drop(Box::from_raw(ptr));
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const TaskbarListener;
            if !ptr.is_null() {
                let state = &*ptr;
                if state.msg != 0 && msg == state.msg {
                    if state.tx.unbounded_send(Message::RecreateTray).is_err() {
                        DestroyWindow(hwnd);
                        PostQuitMessage(0);
                    }
                    return 0;
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
    }
}

pub fn events() -> impl iced::futures::Stream<Item = Message> {
    let (tx, rx) = mpsc::unbounded();
    let click_tx = tx.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button,
            button_state: MouseButtonState::Up,
            position,
            ..
        } = event
        {
            drop(click_tx.unbounded_send(match button {
                MouseButton::Left => Message::Open,
                MouseButton::Right => {
                    Message::Popup(Point::new(position.x as f32, position.y as f32))
                }
                _ => return,
            }));
        }
    }));
    let taskbar_tx = tx;
    drop(
        std::thread::Builder::new()
            .name("taskbar-listener".into())
            .spawn(move || {
                use std::ptr::{null, null_mut};
                use windows_sys::{
                    core::w,
                    Win32::{
                        Foundation::{GetLastError, ERROR_CLASS_ALREADY_EXISTS},
                        UI::WindowsAndMessaging::*,
                    },
                };
                // SAFETY: `class_name` and `"TaskbarCreated"` are static null-terminated UTF-16
                // strings; `state` is a valid `Box::into_raw` pointer passed to `lpCreateParams`
                // and reclaimed on `CreateWindowExW` failure or in `taskbar_proc` on `WM_NCDESTROY`.
                unsafe {
                    let class_name = w!("DawklyTaskbarListener");
                    let wc = WNDCLASSW {
                        lpfnWndProc: Some(taskbar_proc),
                        lpszClassName: class_name,
                        ..Default::default()
                    };
                    if RegisterClassW(&wc) == 0 && GetLastError() != ERROR_CLASS_ALREADY_EXISTS {
                        return;
                    }
                    let taskbar_msg = RegisterWindowMessageW(w!("TaskbarCreated"));
                    if taskbar_msg == 0 {
                        return;
                    }
                    let state = Box::into_raw(Box::new(TaskbarListener {
                        msg: taskbar_msg,
                        tx: taskbar_tx,
                    }));
                    // Must be a top-level hidden window (not HWND_MESSAGE) to receive TaskbarCreated broadcasts.
                    let hwnd = CreateWindowExW(
                        0,
                        class_name,
                        null(),
                        WS_POPUP,
                        0,
                        0,
                        0,
                        0,
                        null_mut(),
                        null_mut(),
                        null_mut(),
                        state.cast(),
                    );
                    if hwnd.is_null() {
                        drop(Box::from_raw(state));
                        return;
                    }
                    let mut msg = MSG::default();
                    while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }),
    );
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
        // SAFETY: `raw.hwnd` is the live window `HWND` on the UI thread; GDI region
        // handles are checked non-null and deleted unless transferred to `SetWindowRgn`.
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
    // SAFETY: `WindowFromPoint` and `GetAncestor` accept any `POINT`/`HWND`, and
    // `GetClassNameW` writes into an initialized 96-element `u16` stack buffer.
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
    // SAFETY: `IsWindowVisible` safely validates any `HWND` argument.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::IsWindowVisible(handle as _) != 0 }
}

pub fn show(id: iced::window::Id, passive: bool, dark: bool) -> iced::Task<Message> {
    use iced::window::{self, raw_window_handle::RawWindowHandle};
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::{
            Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE},
            Gdi::{CreateSolidBrush, DeleteObject, FillRect, GetDC, ReleaseDC},
        },
        UI::WindowsAndMessaging::*,
    };
    window::run(id, move |window| {
        let mut handle = 0isize;
        if let Ok(RawWindowHandle::Win32(raw)) = window.window_handle().map(|h| h.as_raw()) {
            handle = raw.hwnd.get();
            let hwnd = handle as _;
            // SAFETY: `raw.hwnd` is the live popup window `HWND` on the UI thread;
            // `DwmSetWindowAttribute` receives a valid `i32` pointer with `size_of::<i32>()`,
            // and the GDI DC/brush are checked non-null and released/deleted before returning.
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
                let dark_flag = i32::from(dark);
                DwmSetWindowAttribute(
                    hwnd,
                    DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                    (&dark_flag as *const i32).cast(),
                    std::mem::size_of::<i32>() as u32,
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
                let mut bounds = RECT::default();
                if GetClientRect(hwnd, &mut bounds) != 0 {
                    let dc = GetDC(hwnd);
                    if !dc.is_null() {
                        let brush = CreateSolidBrush(if dark { 0x0025_2120 } else { 0x00ff_ffff });
                        if !brush.is_null() {
                            FillRect(dc, &bounds, brush);
                            DeleteObject(brush);
                        }
                        ReleaseDC(hwnd, dc);
                    }
                }
                ShowWindow(hwnd, if passive { SW_SHOWNOACTIVATE } else { SW_SHOW });
            }
        }
        Message::Handle(id, handle)
    })
}
