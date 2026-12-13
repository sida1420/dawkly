use std::{cell::RefCell, time::Duration};

use tauri::{async_runtime::JoinHandle, Manager, PhysicalPosition, WebviewWindow};
use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::WindowsAndMessaging::{
        GetForegroundWindow, GetShellWindow, GetWindowThreadProcessId, WindowFromPoint,
    },
};

#[derive(Clone, Copy)]
pub(super) struct OpeningFocus {
    window: usize,
    shell: u32,
}

impl OpeningFocus {
    pub(super) fn capture(point: PhysicalPosition<f64>) -> Self {
        let shell = owner(unsafe { GetShellWindow() });
        let target = unsafe {
            WindowFromPoint(POINT {
                x: point.x.round() as i32,
                y: point.y.round() as i32,
            })
        };
        Self {
            window: foreground(),
            shell: if owner(target) == shell { shell } else { 0 },
        }
    }
}

thread_local! {
    static WATCH: RefCell<Option<JoinHandle<()>>> = const { RefCell::new(None) };
}

pub(super) fn start(window: &WebviewWindow, opening: OpeningFocus, id: u32) -> tauri::Result<()> {
    let popup = window.hwnd()?.0 as usize;
    stop();
    let owned = window.clone();
    let watch = tauri::async_runtime::spawn(async move {
        let mut popup_was_focused = false;
        loop {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let active = foreground();
            if active == popup {
                popup_was_focused = true;
                continue;
            }
            let opening_has_focus = if opening.shell != 0 {
                owner(active as HWND) == opening.shell
            } else {
                active == opening.window
            };
            if active == 0 || (!popup_was_focused && opening_has_focus) {
                continue;
            }
            let popup_window = owned.clone();
            let _ = owned.run_on_main_thread(move || {
                let app = popup_window.app_handle();
                let is_current = app
                    .get_webview_window(super::LABEL)
                    .and_then(|window| window.hwnd().ok())
                    .is_some_and(|hwnd| hwnd.0 as usize == popup);
                if is_current && super::is_current(app, id) {
                    crate::spike_log::record(
                        app,
                        format_args!("tray_popup_dismissed reason=foreground"),
                    );
                    super::dismiss(app);
                }
            });
            return;
        }
    });
    WATCH.with(|slot| *slot.borrow_mut() = Some(watch));
    Ok(())
}

pub(super) fn stop() {
    if let Some(watch) = WATCH.with(|slot| slot.borrow_mut().take()) {
        watch.abort();
    }
}

fn foreground() -> usize {
    unsafe { GetForegroundWindow() as usize }
}

fn owner(window: HWND) -> u32 {
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    process
}
