use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::{
    desktop::{check_main, queue_open, quit_app, MAIN},
    reminder::{self, MuteChoice, MuteStatus},
    spike_log::record,
};

#[cfg(windows)]
mod focus;
mod placement;
use placement::{Anchor, FLYOUT_OFFSET, PANEL_WIDTH, SHADOW_SPACE};

pub const LABEL: &str = "tray-popup";
const SCHEDULE_EVENT: &str = "dawkly://tray-schedule";

#[derive(Clone, Deserialize, PartialEq, Serialize)]
pub struct TrayBlock {
    start: i64,
    end: i64,
    name: String,
    color: String,
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
pub(crate) enum Clock {
    #[default]
    #[serde(rename = "24")]
    Full,
    #[serde(rename = "12")]
    Half,
}

#[derive(Clone, Default, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Default, PartialEq, Serialize)]
struct TraySchedule {
    blocks: Vec<TrayBlock>,
    clock: Clock,
    theme: Theme,
}

#[derive(Default)]
pub struct TrayPopup {
    schedule: TraySchedule,
    anchor: Option<Anchor>,
    #[cfg(windows)]
    opening_focus: Option<focus::OpeningFocus>,
    creating: bool,
    retain_exit: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    #[serde(flatten)]
    schedule: TraySchedule,
    #[serde(flatten)]
    mute: MuteStatus,
    panel_width: u32,
    shadow_space: u32,
    flyout_offset: u32,
    flyout_left: bool,
}

impl TrayPopup {
    fn snapshot(&self, mute: MuteStatus) -> Snapshot {
        Snapshot {
            schedule: self.schedule.clone(),
            mute,
            panel_width: PANEL_WIDTH,
            shadow_space: SHADOW_SPACE,
            flyout_offset: FLYOUT_OFFSET,
            flyout_left: self.anchor.is_some_and(|anchor| anchor.flyout_left),
        }
    }
}

pub fn toggle(app: &AppHandle, anchor: PhysicalPosition<f64>) -> tauri::Result<()> {
    let state = app.state::<Mutex<TrayPopup>>();
    if let Some(window) = app.get_webview_window(LABEL) {
        if window.is_visible()? {
            dismiss(app);
        }
        return Ok(());
    }
    let monitor = match app.monitor_from_point(anchor.x, anchor.y)? {
        Some(monitor) => Some(monitor),
        None => app.primary_monitor()?,
    };
    {
        let mut popup = state.lock().unwrap();
        if popup.creating {
            return Ok(());
        }
        popup.anchor = Some(Anchor::new(anchor, monitor.as_ref()));
        #[cfg(windows)]
        {
            popup.opening_focus = Some(focus::OpeningFocus::capture(anchor));
        }
        popup.creating = true;
    }
    let result = WebviewWindowBuilder::new(app, LABEL, WebviewUrl::App("tray.html".into()))
        .title("Dawkly tray")
        .decorations(false)
        .shadow(false)
        .transparent(true)
        .resizable(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .visible(false)
        .focused(false)
        .focusable(false)
        .inner_size(f64::from(PANEL_WIDTH + 2 * SHADOW_SPACE), 180.0)
        .build();
    let mut popup = state.lock().unwrap();
    popup.creating = false;
    if result.is_err() {
        popup.anchor = None;
    }
    result.map(|_| ())
}

pub fn dismiss(app: &AppHandle) {
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    let state = app.state::<Mutex<TrayPopup>>();
    let anchor = {
        let mut popup = state.lock().unwrap();
        let Some(anchor) = popup.anchor.take() else {
            return;
        };
        popup.retain_exit = app.get_webview_window(MAIN).is_none();
        anchor
    };
    #[cfg(windows)]
    focus::stop();
    if let Err(error) = window.destroy() {
        {
            let mut popup = state.lock().unwrap();
            popup.anchor = Some(anchor);
            popup.retain_exit = false;
        }
        record(app, format_args!("tray_popup_destroy_failed error={error}"));
    }
}

pub fn stays_open(app: &AppHandle) -> bool {
    app.get_webview_window(LABEL).is_some()
        && app
            .state::<Mutex<TrayPopup>>()
            .lock()
            .unwrap()
            .anchor
            .is_some()
}

pub fn take_resident_exit(app: &AppHandle) -> bool {
    std::mem::take(&mut app.state::<Mutex<TrayPopup>>().lock().unwrap().retain_exit)
}

pub fn window_event(window: &Window, event: &WindowEvent) {
    match event {
        WindowEvent::CloseRequested { api, .. } => {
            api.prevent_close();
            dismiss(window.app_handle());
        }
        #[cfg(windows)]
        WindowEvent::Destroyed => focus::stop(),
        _ => {}
    }
}

fn check_popup(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == LABEL {
        Ok(())
    } else {
        Err("Unexpected tray window".into())
    }
}

#[tauri::command]
pub(crate) fn sync_tray_schedule(
    window: WebviewWindow,
    blocks: Vec<TrayBlock>,
    clock: Clock,
    theme: Theme,
) -> Result<(), String> {
    check_main(&window)?;
    let update = {
        let state = window.state::<Mutex<TrayPopup>>();
        let mut popup = state.lock().unwrap();
        let schedule = TraySchedule {
            blocks,
            clock,
            theme,
        };
        if popup.schedule == schedule {
            return Ok(());
        }
        popup.schedule = schedule;
        popup.anchor.map(|_| popup.schedule.clone())
    };
    if let Some(schedule) = update {
        window
            .emit_to(EventTarget::webview_window(LABEL), SCHEDULE_EVENT, schedule)
            .map_err(|error| error.to_string())?;
    }
    Ok(())
}

#[tauri::command]
pub fn tray_snapshot(window: WebviewWindow) -> Result<Snapshot, String> {
    check_popup(&window)?;
    Ok(window
        .state::<Mutex<TrayPopup>>()
        .lock()
        .unwrap()
        .snapshot(reminder::mute_status(window.app_handle())))
}

#[tauri::command]
pub async fn tray_layout(window: WebviewWindow, height: u32, flyout: bool) -> Result<(), String> {
    check_popup(&window)?;
    let owned = window.clone();
    let (send, receive) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            let result = layout(&owned, height, flyout);
            if let Err(error) = &result {
                record(
                    owned.app_handle(),
                    format_args!("tray_popup_layout_failed error={error}"),
                );
            }
            let _ = send.send(result);
        })
        .map_err(|error| error.to_string())?;
    receive
        .await
        .map_err(|error| error.to_string())?
        .map_err(|error| error.to_string())
}

fn layout(window: &WebviewWindow, height: u32, flyout: bool) -> tauri::Result<()> {
    let state = window.state::<Mutex<TrayPopup>>();
    let Some(anchor) = state.lock().unwrap().anchor else {
        return Ok(());
    };
    let (size, position) = anchor.layout(height, flyout);
    window.set_size(size)?;
    if let Some(position) = position {
        window.set_position(position)?;
    }
    if !window.is_visible()? {
        window.show()?;
        window.set_focusable(true)?;
        #[cfg(windows)]
        {
            let opening = state.lock().unwrap().opening_focus.take();
            if let Some(opening) = opening {
                focus::start(window, opening)?;
            }
        }
        record(window.app_handle(), format_args!("tray_popup_open"));
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Action {
    Open,
    Close,
    Quit,
    Hour,
    Tomorrow,
    UntilResumed,
    Resume,
}

#[tauri::command]
pub async fn tray_action(
    window: WebviewWindow,
    action: Action,
    until: Option<u64>,
) -> Result<Option<MuteStatus>, String> {
    check_popup(&window)?;
    let choice = match action {
        Action::Hour => MuteChoice::Hour,
        Action::Tomorrow => MuteChoice::Tomorrow(until),
        Action::UntilResumed => MuteChoice::UntilResumed,
        Action::Resume => MuteChoice::Resume,
        Action::Open | Action::Close | Action::Quit => {
            // Recreating the timetable must run outside the WebView2 IPC callback.
            let app = window.app_handle().clone();
            window
                .run_on_main_thread(move || match action {
                    Action::Quit => quit_app(&app),
                    Action::Open => queue_open(&app, "tray-popup"),
                    _ => dismiss(&app),
                })
                .map_err(|error| error.to_string())?;
            return Ok(None);
        }
    };
    reminder::set_mute(window.app_handle(), choice)
        .map(Some)
        .map_err(str::to_owned)
}
