use std::{sync::Mutex, time::Duration};

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use crate::{reminder, spike_log::record};
pub use lifecycle::ClosePolicy;
use lifecycle::Lifecycle;
use tray::popup;

const MAIN: &str = "main";
const PRESENTATION_EVENT: &str = "dawkly://presentation-changed";
const SUSPEND_TIMEOUT: Duration = Duration::from_millis(250);

pub(crate) mod backup_dialog;
mod lifecycle;
#[cfg(windows)]
mod native_frame;
#[cfg(windows)]
mod placement;
pub(crate) mod tray;

#[derive(Clone, Copy, Default, Serialize)]
pub struct Presentation {
    id: u32,
    active: bool,
    native_caption_height: Option<i32>,
}

struct Desktop {
    policy: ClosePolicy,
    lifecycle: Mutex<Lifecycle>,
    #[cfg(windows)]
    placement: placement::Tracker,
}

pub fn setup(
    app: &AppHandle,
    policy: ClosePolicy,
    no_tray: bool,
    automatic: bool,
) -> tauri::Result<()> {
    app.manage(Desktop {
        policy,
        lifecycle: Mutex::default(),
        #[cfg(windows)]
        placement: placement::Tracker::load(app),
    });
    app.manage(Mutex::new(popup::TrayPopup::default()));
    let workspace = app.state::<crate::workspace::WorkspaceState>();
    popup::refresh_workspace(app, &workspace.lock().unwrap().workspace);
    if no_tray {
        record(app, format_args!("tray_disabled"));
    } else if let Err(error) = tray::install(app) {
        record(app, format_args!("tray_unavailable error={error}"));
    }
    record(app, format_args!("startup policy={policy:?}"));
    if crate::startup::should_open(app, automatic, tray::is_reachable(app)) {
        if !automatic {
            crate::startup::remember(app, false);
        }
        open_or_focus(app, "startup")
    } else {
        record(app, format_args!("startup_to_tray"));
        Ok(())
    }
}

pub fn queue_open(app: &AppHandle, origin: &'static str) {
    record(app, format_args!("open_request origin={origin}"));
    let handle = app.clone();
    if let Err(error) = app.run_on_main_thread(move || {
        if handle.try_state::<Desktop>().is_some() {
            if let Err(error) = open_or_focus(&handle, origin) {
                record(
                    &handle,
                    format_args!("open_failed origin={origin} error={error}"),
                );
            }
        }
    }) {
        record(
            app,
            format_args!("open_failed origin={origin} error={error}"),
        );
    }
}

fn open_or_focus(app: &AppHandle, origin: &'static str) -> tauri::Result<()> {
    let desktop = app.state::<Desktop>();
    if !desktop.lifecycle.lock().unwrap().can_open_now() {
        return Ok(());
    }
    if matches!(
        origin,
        "tray-left" | "tray" | "tray-popup" | "second-launch"
    ) {
        crate::startup::remember(app, false);
    }

    let window = app.get_webview_window(MAIN);
    if let Some(window) = &window {
        if window.is_visible()?
            && !window.is_minimized()?
            && desktop.lifecycle.lock().unwrap().presentation.active
        {
            let focused = window.set_focus();
            popup::dismiss(app);
            return focused;
        }
    }

    let presentation = desktop.lifecycle.lock().unwrap().next_presentation(true);
    record(
        app,
        format_args!("presentation_start id={} origin={origin}", presentation.id),
    );
    if let Some(window) = window {
        window.show()?;
        window.unminimize()?;
        let focus = window.set_focus();
        window.emit(PRESENTATION_EVENT, presentation)?;
        focus?;
    } else {
        // WebView2 setup pumps native messages while it waits for the controller.
        desktop.lifecycle.lock().unwrap().creating = true;
        let result = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::App("index.html".into()))
            .title("Dawkly")
            .visible(false)
            .inner_size(1040.0, 720.0)
            .min_inner_size(640.0, 460.0)
            .build();
        desktop.lifecycle.lock().unwrap().creating = false;
        let window = result?;
        #[cfg(windows)]
        {
            if let Err(error) = native_frame::install(&window) {
                record(app, format_args!("native_frame_failed error={error}"));
            }
            let mut lifecycle = desktop.lifecycle.lock().unwrap();
            lifecycle.presentation.native_caption_height =
                native_frame::is_integrated(&window).then_some(native_frame::HEIGHT_DIP);
        }
        #[cfg(windows)]
        let maximized = match desktop.placement.restore(window.hwnd()?.0) {
            Ok(maximized) => maximized,
            Err(error) => {
                record(
                    app,
                    format_args!("window_placement_restore_failed error={error}"),
                );
                false
            }
        };
        window.show()?;
        #[cfg(windows)]
        if maximized {
            window.maximize()?;
        }
        window.set_focus()?;
        let presentation = desktop.lifecycle.lock().unwrap().presentation;
        window.emit(PRESENTATION_EVENT, presentation)?;
    }
    popup::dismiss(app);
    Ok(())
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if window.label() == popup::LABEL {
        popup::window_event(window, event);
        return;
    }
    if window.label() != MAIN {
        return;
    }
    let app = window.app_handle();
    let desktop = app.state::<Desktop>();
    match event {
        #[cfg(windows)]
        WindowEvent::Moved(_)
        | WindowEvent::Resized(_)
        | WindowEvent::ScaleFactorChanged { .. } => {
            if let Ok(hwnd) = window.hwnd() {
                desktop.placement.observe(app, hwnd.0);
            }
        }
        WindowEvent::CloseRequested { api, .. } => {
            if desktop.lifecycle.lock().unwrap().exiting {
                return;
            }
            api.prevent_close();
            #[cfg(windows)]
            if let Ok(hwnd) = window.hwnd() {
                desktop.placement.observe(app, hwnd.0);
                desktop.placement.flush(app);
            }
            #[cfg(windows)]
            if window
                .hwnd()
                .is_ok_and(|hwnd| native_frame::take_shift_close(hwnd.0))
            {
                quit_app(app);
                return;
            }
            request_close(window, &desktop);
        }
        WindowEvent::Destroyed => {
            let another_window = popup::stays_open(app);
            let reopen = desktop
                .lifecycle
                .lock()
                .unwrap()
                .observe_destroy(another_window);
            record(app, format_args!("window_destroyed"));
            if reopen {
                queue_open(app, "destroy-settled");
            }
        }
        _ => {}
    }
}

fn request_close(window: &Window, desktop: &Desktop) {
    let app = window.app_handle();
    if !tray::is_reachable(app) {
        let result = window.minimize();
        record(app, format_args!("taskbar_fallback result={result:?}"));
        return;
    }

    let action = desktop.policy;
    let Some(presentation) = desktop.lifecycle.lock().unwrap().begin_close(action) else {
        return;
    };
    record(
        app,
        format_args!("close_requested id={} action={action:?}", presentation.id),
    );
    if let Err(error) = window.emit(PRESENTATION_EVENT, presentation) {
        record(
            app,
            format_args!("suspend_event_failed id={} error={error}", presentation.id),
        );
    }

    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(SUSPEND_TIMEOUT).await;
        let owned = handle.clone();
        let _ = handle.run_on_main_thread(move || finish_close(&owned, presentation.id, None));
    });
}

fn finish_close(app: &AppHandle, id: u32, clock_ticks: Option<u32>) {
    let desktop = app.state::<Desktop>();
    let Some(action) = desktop.lifecycle.lock().unwrap().take_close(id) else {
        return;
    };
    match clock_ticks {
        Some(ticks) => record(app, format_args!("suspended id={id} clock_ticks={ticks}")),
        None => record(app, format_args!("suspend_timeout id={id}")),
    }
    let result = app.get_webview_window(MAIN).map(|window| match action {
        ClosePolicy::Hide => window.hide(),
        ClosePolicy::Destroy => window.destroy(),
    });
    record(
        app,
        format_args!("close_action id={id} action={action:?} result={result:?}"),
    );
    if matches!(result, Some(Ok(()))) {
        crate::startup::remember(app, true);
    }
    if action != ClosePolicy::Destroy || !matches!(result, Some(Ok(()))) {
        let reopen = desktop.lifecycle.lock().unwrap().settle_close();
        if reopen || !matches!(result, Some(Ok(()))) {
            queue_open(app, "close-settled");
        }
    }
}

pub fn retain_after_window_destroy(app: &AppHandle) -> bool {
    let desktop = app.state::<Desktop>();
    let reopen = {
        let mut lifecycle = desktop.lifecycle.lock().unwrap();
        if lifecycle.exiting {
            return false;
        }
        if !lifecycle.retain_after_destroy(popup::take_resident_exit(app)) {
            return false;
        }
        lifecycle.take_reopen()
    };
    record(app, format_args!("retained_after_destroy"));
    if reopen {
        queue_open(app, "destroy-settled");
    }
    true
}

pub fn stop(app: &AppHandle) {
    if let Some(desktop) = app.try_state::<Desktop>() {
        if !desktop.lifecycle.lock().unwrap().stop() {
            return;
        }
        #[cfg(windows)]
        {
            if let Some(hwnd) = app
                .get_webview_window(MAIN)
                .and_then(|window| window.hwnd().ok())
            {
                desktop.placement.observe(app, hwnd.0);
            }
            desktop.placement.flush(app);
        }
    }
    reminder::cancel(app);
    crate::scheduler::stop(app);
    record(app, format_args!("exit"));
}

fn quit_app(app: &AppHandle) {
    stop(app);
    app.exit(0);
}

pub(crate) fn open_folder(_window: &WebviewWindow, path: &std::path::Path) -> Result<(), String> {
    #[cfg(windows)]
    {
        use std::{os::windows::ffi::OsStrExt, ptr::null};
        use windows_sys::{
            core::w,
            Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
        };
        let hwnd = _window.hwnd().map_err(|error| error.to_string())?;
        let path: Vec<u16> = path.as_os_str().encode_wide().chain([0]).collect();
        let result = unsafe {
            ShellExecuteW(
                hwnd.0,
                w!("open"),
                path.as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            )
        };
        if result as isize <= 32 {
            return Err(format!(
                "Windows could not open the data folder (code {}).",
                result as isize
            ));
        }
    }
    #[cfg(not(windows))]
    {
        let opener = if cfg!(target_os = "macos") {
            "open"
        } else {
            "xdg-open"
        };
        std::process::Command::new(opener)
            .arg(path)
            .spawn()
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

pub(crate) fn check_main(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == MAIN {
        Ok(())
    } else {
        Err("Unexpected timetable window".into())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowAction {
    Quit,
    SystemMenu,
}

#[tauri::command]
pub async fn window_action(window: WebviewWindow, action: WindowAction) -> Result<(), String> {
    check_main(&window)?;
    match action {
        WindowAction::Quit => {
            quit_app(window.app_handle());
        }
        WindowAction::SystemMenu => {
            #[cfg(windows)]
            {
                let owned = window.clone();
                window
                    .run_on_main_thread(move || native_frame::show_system_menu(&owned))
                    .map_err(|error| error.to_string())?;
            }
        }
    };
    Ok(())
}

#[tauri::command]
pub fn window_caption_appearance(
    window: WebviewWindow,
    color: [u8; 3],
    dark: bool,
    theme: Option<tauri::Theme>,
) -> Result<(), String> {
    check_main(&window)?;
    #[cfg(windows)]
    {
        let owned = window.clone();
        window
            .run_on_main_thread(move || native_frame::set_appearance(&owned, color, dark, theme))
            .map_err(|error| error.to_string())?;
    }
    #[cfg(not(windows))]
    let _ = (color, dark, theme);
    Ok(())
}

#[tauri::command]
pub fn presentation(window: WebviewWindow) -> Result<Presentation, String> {
    check_main(&window)?;
    let desktop = window.state::<Desktop>();
    let presentation = desktop.lifecycle.lock().unwrap().presentation;
    Ok(presentation)
}

#[tauri::command]
pub async fn timetable_ready(
    window: WebviewWindow,
    id: u32,
    clock_ticks: u32,
    settings: bool,
) -> Result<(), String> {
    check_main(&window)?;
    let desktop = window.state::<Desktop>();
    if !desktop.lifecycle.lock().unwrap().mark_ready(id) {
        record(window.app_handle(), format_args!("ready_ignored id={id}"));
        return Ok(());
    }
    record(
        window.app_handle(),
        format_args!("ready id={id} clock_ticks={clock_ticks} settings={settings}"),
    );
    #[cfg(windows)]
    if id == 1 && desktop.policy == ClosePolicy::Hide {
        // Creating WebView2 must run after the native IPC callback has returned.
        let app = window.app_handle().clone();
        window
            .run_on_main_thread(move || {
                if !app.state::<Desktop>().lifecycle.lock().unwrap().exiting
                    && tray::is_reachable(&app)
                {
                    if let Err(error) = popup::prewarm(&app) {
                        record(
                            &app,
                            format_args!("tray_popup_prewarm_failed error={error}"),
                        );
                    } else {
                        record(&app, format_args!("tray_popup_prewarmed"));
                    }
                }
            })
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub async fn timetable_suspended(
    window: WebviewWindow,
    id: u32,
    clock_ticks: u32,
) -> Result<(), String> {
    check_main(&window)?;
    let app = window.app_handle().clone();
    window
        .run_on_main_thread(move || finish_close(&app, id, Some(clock_ticks)))
        .map_err(|error| error.to_string())
}
