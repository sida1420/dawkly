use std::{sync::Mutex, time::Duration};

use serde::{Deserialize, Serialize};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle, Emitter, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, Window,
    WindowEvent,
};

use crate::{
    arm_reminder, cancel_reminder,
    close_policy::{CloseAction, ClosePolicy, Destruction},
    reminder::Delivery,
    spike_log::SpikeLog,
};

const MAIN: &str = "main";
const TRAY: &str = "dawkly-tray";
const PRESENTATION_EVENT: &str = "dawkly://presentation-changed";

#[cfg(windows)]
mod native_frame;

#[derive(Clone, Copy, Default, Serialize)]
pub struct Presentation {
    id: u32,
    active: bool,
    native_caption_height: Option<i32>,
}

struct Desktop {
    policy: ClosePolicy,
    lifecycle: Mutex<Lifecycle>,
}

#[derive(Default)]
struct Lifecycle {
    presentation: Presentation,
    ready: bool,
    pending_close: Option<CloseAction>,
    destruction: Destruction,
    creating: bool,
    reopen_requested: bool,
    exiting: bool,
}

impl Lifecycle {
    fn next_presentation(&mut self, active: bool) -> Presentation {
        self.presentation.id += 1;
        self.presentation.active = active;
        self.ready = false;
        self.presentation
    }
}

pub fn setup(app: &AppHandle, policy: ClosePolicy, no_tray: bool) -> tauri::Result<()> {
    app.manage(Desktop {
        policy,
        lifecycle: Mutex::default(),
    });
    if no_tray {
        record(app, format_args!("tray_disabled"));
    } else if let Err(error) = create_tray(app) {
        record(app, format_args!("tray_unavailable error={error}"));
    }
    record(app, format_args!("startup policy={policy:?}"));
    open_or_focus(app, "startup")
}

fn create_tray(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open Dawkly", true, None::<&str>)?;
    let reminder = MenuItem::with_id(
        app,
        "reminder",
        "Test reminder in 10 seconds",
        true,
        None::<&str>,
    )?;
    let toast = MenuItem::with_id(
        app,
        "toast",
        "Test toast only in 10 seconds",
        true,
        None::<&str>,
    )?;
    let wav = MenuItem::with_id(
        app,
        "wav",
        "Test WAV only in 10 seconds",
        true,
        None::<&str>,
    )?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &separator, &reminder, &toast, &wav, &quit])?;
    TrayIconBuilder::with_id(TRAY)
        .icon(app.default_window_icon().expect("bundled app icon").clone())
        .tooltip("Dawkly")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => queue_open(app, "tray"),
            "reminder" => arm_reminder(app, Delivery::Both),
            "toast" => arm_reminder(app, Delivery::Toast),
            "wav" => arm_reminder(app, Delivery::Wav),
            "quit" => quit_app(app),
            _ => {}
        })
        .build(app)?;
    Ok(())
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
    {
        let mut lifecycle = desktop.lifecycle.lock().unwrap();
        if lifecycle.exiting || lifecycle.creating {
            return Ok(());
        }
        if lifecycle.pending_close.is_some() || lifecycle.destruction.is_pending() {
            lifecycle.reopen_requested = true;
            return Ok(());
        }
    }

    let window = app.get_webview_window(MAIN);
    if let Some(window) = &window {
        if window.is_visible()?
            && !window.is_minimized()?
            && desktop.lifecycle.lock().unwrap().presentation.active
        {
            return window.set_focus();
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
        window.show()?;
        window.set_focus()?;
        let presentation = desktop.lifecycle.lock().unwrap().presentation;
        window.emit(PRESENTATION_EVENT, presentation)?;
    }
    Ok(())
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    if window.label() != MAIN {
        return;
    }
    let app = window.app_handle();
    let desktop = app.state::<Desktop>();
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            if desktop.lifecycle.lock().unwrap().exiting {
                return;
            }
            api.prevent_close();
            request_close(window, &desktop);
        }
        WindowEvent::Destroyed => {
            desktop
                .lifecycle
                .lock()
                .unwrap()
                .destruction
                .observe_window_destroyed();
            record(app, format_args!("window_destroyed"));
        }
        _ => {}
    }
}

fn request_close(window: &Window, desktop: &Desktop) {
    let app = window.app_handle();
    let action = desktop.policy.action(tray_is_reachable(app));
    if action == CloseAction::Minimize {
        let result = window.minimize();
        record(app, format_args!("taskbar_fallback result={result:?}"));
        return;
    }

    let presentation = {
        let mut lifecycle = desktop.lifecycle.lock().unwrap();
        if !lifecycle.presentation.active || lifecycle.pending_close.is_some() {
            return;
        }
        lifecycle.pending_close = Some(action);
        lifecycle.next_presentation(false)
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
        tokio::time::sleep(Duration::from_millis(250)).await;
        let owned = handle.clone();
        let _ = handle.run_on_main_thread(move || finish_close(&owned, presentation.id, None));
    });
}

fn tray_is_reachable(app: &AppHandle) -> bool {
    let Some(tray) = app.tray_by_id(TRAY) else {
        return false;
    };
    // On Windows the handle can still exist while Explorer is recreating its taskbar.
    #[cfg(windows)]
    {
        matches!(tray.rect(), Ok(Some(_)))
    }

    #[cfg(not(windows))]
    {
        drop(tray);
        true
    }
}

fn finish_close(app: &AppHandle, id: u32, clock_ticks: Option<u32>) {
    let desktop = app.state::<Desktop>();
    let action = {
        let mut lifecycle = desktop.lifecycle.lock().unwrap();
        if lifecycle.exiting || lifecycle.presentation.id != id {
            return;
        }
        let Some(action) = lifecycle.pending_close.take() else {
            return;
        };
        if action == CloseAction::Destroy {
            lifecycle.destruction.begin();
        }
        action
    };
    match clock_ticks {
        Some(ticks) => record(app, format_args!("suspended id={id} clock_ticks={ticks}")),
        None => record(app, format_args!("suspend_timeout id={id}")),
    }
    let result = app.get_webview_window(MAIN).map(|window| match action {
        CloseAction::Hide => window.hide(),
        CloseAction::Destroy => window.destroy(),
        CloseAction::Minimize => window.minimize(),
    });
    record(
        app,
        format_args!("close_action id={id} action={action:?} result={result:?}"),
    );
    if action != CloseAction::Destroy || !matches!(result, Some(Ok(()))) {
        let reopen = {
            let mut lifecycle = desktop.lifecycle.lock().unwrap();
            lifecycle.destruction = Destruction::Idle;
            std::mem::take(&mut lifecycle.reopen_requested)
        };
        if reopen || !matches!(result, Some(Ok(()))) {
            queue_open(app, "close-settled");
        }
    }
}

pub fn retain_after_window_destroy(app: &AppHandle) -> bool {
    let desktop = app.state::<Desktop>();
    let reopen = {
        let mut lifecycle = desktop.lifecycle.lock().unwrap();
        if lifecycle.exiting || !lifecycle.destruction.finish_implicit_exit() {
            return false;
        }
        std::mem::take(&mut lifecycle.reopen_requested)
    };
    record(app, format_args!("retained_after_destroy"));
    if reopen {
        queue_open(app, "destroy-settled");
    }
    true
}

pub fn stop(app: &AppHandle) {
    if let Some(desktop) = app.try_state::<Desktop>() {
        let mut lifecycle = desktop.lifecycle.lock().unwrap();
        if lifecycle.exiting {
            return;
        }
        lifecycle.exiting = true;
        lifecycle.pending_close = None;
        lifecycle.destruction = Destruction::Idle;
        lifecycle.reopen_requested = false;
    }
    cancel_reminder(app);
    record(app, format_args!("exit"));
}

fn quit_app(app: &AppHandle) {
    stop(app);
    app.exit(0);
}

fn record(app: &AppHandle, message: std::fmt::Arguments<'_>) {
    if let Some(log) = app.try_state::<SpikeLog>() {
        log.record(message);
    }
}

fn check_main(window: &WebviewWindow) -> Result<(), String> {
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
pub fn window_action(window: WebviewWindow, action: WindowAction) -> Result<(), String> {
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
pub fn timetable_ready(
    window: WebviewWindow,
    id: u32,
    clock_ticks: u32,
    settings: bool,
) -> Result<(), String> {
    check_main(&window)?;
    let desktop = window.state::<Desktop>();
    let mut lifecycle = desktop.lifecycle.lock().unwrap();
    if lifecycle.exiting
        || lifecycle.ready
        || !lifecycle.presentation.active
        || lifecycle.presentation.id != id
    {
        drop(lifecycle);
        record(window.app_handle(), format_args!("ready_ignored id={id}"));
        return Ok(());
    }
    lifecycle.ready = true;
    drop(lifecycle);
    record(
        window.app_handle(),
        format_args!("ready id={id} clock_ticks={clock_ticks} settings={settings}"),
    );
    Ok(())
}

#[tauri::command]
pub fn timetable_suspended(window: WebviewWindow, id: u32, clock_ticks: u32) -> Result<(), String> {
    check_main(&window)?;
    let app = window.app_handle().clone();
    window
        .run_on_main_thread(move || finish_close(&app, id, Some(clock_ticks)))
        .map_err(|error| error.to_string())
}
