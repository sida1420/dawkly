use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{
    AppHandle, Emitter, EventTarget, Manager, PhysicalPosition, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder, Window, WindowEvent,
};

use crate::{
    desktop::{queue_open, quit_app, MAIN},
    reminder::{self, MuteChoice, MuteStatus},
    spike_log::record,
};

#[cfg(windows)]
mod focus;
mod placement;
use placement::{Anchor, FLYOUT_OFFSET, PANEL_WIDTH, SHADOW_SPACE};

pub const LABEL: &str = "tray-popup";
const SCHEDULE_EVENT: &str = "dawkly://tray-schedule";
const PRESENTATION_EVENT: &str = "dawkly://tray-presentation";

#[derive(Clone, PartialEq, Serialize)]
struct TrayBlock {
    id: String,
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
    presentation_id: u32,
    retain_exit: bool,
}

#[derive(Serialize)]
pub struct Presentation {
    id: u32,
    snapshot: Option<Snapshot>,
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
    fn begin_open(&mut self, anchor: Anchor) -> u32 {
        self.presentation_id = self.presentation_id.wrapping_add(1);
        self.anchor = Some(anchor);
        self.presentation_id
    }

    fn end_open(&mut self) -> Option<Anchor> {
        let anchor = self.anchor.take()?;
        self.presentation_id = self.presentation_id.wrapping_add(1);
        #[cfg(windows)]
        {
            self.opening_focus = None;
        }
        Some(anchor)
    }

    fn anchor_for(&self, id: u32) -> Option<Anchor> {
        self.anchor.filter(|_| self.presentation_id == id)
    }

    fn presentation(&self, app: &AppHandle) -> Presentation {
        Presentation {
            id: self.presentation_id,
            snapshot: self
                .anchor
                .map(|_| self.snapshot(reminder::mute_status(app))),
        }
    }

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

pub(crate) fn refresh_workspace(app: &AppHandle, workspace: &crate::workspace::Workspace) {
    if !stays_open(app) {
        return;
    }
    let schedule = schedule_at(
        workspace,
        crate::scheduler::local_minute(chrono::Local::now()),
    );
    if let Err(error) = update_schedule(app, schedule) {
        record(app, format_args!("tray_schedule_failed error={error}"));
    }
}

fn schedule_at(workspace: &crate::workspace::Workspace, minute: i64) -> TraySchedule {
    let names: std::collections::HashMap<_, _> = workspace
        .schedule
        .activities
        .iter()
        .map(|activity| (activity.id.as_str(), activity.name.as_str()))
        .collect();
    let generated = workspace.schedule.tray_repeats(minute);
    TraySchedule {
        blocks: workspace
            .schedule
            .blocks
            .iter()
            .chain(&generated)
            .filter(|block| block.end > minute)
            .map(|block| TrayBlock {
                id: block.id.clone(),
                start: block.start,
                end: block.end,
                color: block.color.clone(),
                name: names
                    .get(block.activity_id.as_str())
                    .copied()
                    .unwrap_or("Activity")
                    .to_string(),
            })
            .collect(),
        clock: preference(&workspace.preferences, "clock"),
        theme: preference(&workspace.preferences, "theme"),
    }
}

fn preference<T: serde::de::DeserializeOwned + Default>(
    preferences: &serde_json::Value,
    key: &str,
) -> T {
    preferences
        .get(key)
        .cloned()
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

pub fn toggle(app: &AppHandle, anchor: PhysicalPosition<f64>) -> tauri::Result<()> {
    let state = app.state::<Mutex<TrayPopup>>();
    if state.lock().unwrap().anchor.is_some() {
        dismiss(app);
        return Ok(());
    }
    // A just-resumed computer may not have reached the scheduler's next check.
    let workspace = app.state::<crate::workspace::WorkspaceState>();
    let schedule = schedule_at(
        &workspace.lock().unwrap().workspace,
        crate::scheduler::local_minute(chrono::Local::now()),
    );
    let monitor = match app.monitor_from_point(anchor.x, anchor.y)? {
        Some(monitor) => Some(monitor),
        None => app.primary_monitor()?,
    };
    {
        let mut popup = state.lock().unwrap();
        popup.schedule = schedule;
        popup.begin_open(Anchor::new(anchor, monitor.as_ref()));
        #[cfg(windows)]
        {
            popup.opening_focus = Some(focus::OpeningFocus::capture(anchor));
        }
    }
    let result = if let Some(window) = app.get_webview_window(LABEL) {
        let presentation = state.lock().unwrap().presentation(app);
        window.emit_to(
            EventTarget::webview_window(LABEL),
            PRESENTATION_EVENT,
            &presentation,
        )
    } else {
        build_window(app)
    };
    if result.is_err() {
        dismiss(app);
    }
    result
}

fn build_window(app: &AppHandle) -> tauri::Result<()> {
    let state = app.state::<Mutex<TrayPopup>>();
    {
        let mut popup = state.lock().unwrap();
        if popup.creating {
            return Ok(());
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
    state.lock().unwrap().creating = false;
    result.map(|_| ())
}

pub fn dismiss(app: &AppHandle) {
    let state = app.state::<Mutex<TrayPopup>>();
    {
        let mut popup = state.lock().unwrap();
        if popup.end_open().is_none() {
            return;
        }
        popup.schedule = TraySchedule::default();
    }
    let Some(window) = app.get_webview_window(LABEL) else {
        return;
    };
    #[cfg(windows)]
    focus::stop();
    state.lock().unwrap().retain_exit = app.get_webview_window(MAIN).is_none();
    if let Err(error) = window.destroy() {
        state.lock().unwrap().retain_exit = false;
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

#[cfg(windows)]
fn is_current(app: &AppHandle, id: u32) -> bool {
    app.state::<Mutex<TrayPopup>>()
        .lock()
        .unwrap()
        .anchor_for(id)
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

fn update_schedule(app: &AppHandle, schedule: TraySchedule) -> tauri::Result<()> {
    let update = {
        let state = app.state::<Mutex<TrayPopup>>();
        let mut popup = state.lock().unwrap();
        if popup.schedule == schedule {
            return Ok(());
        }
        popup.schedule = schedule;
        popup.anchor.map(|_| popup.schedule.clone())
    };
    if let Some(schedule) = update {
        app.emit_to(EventTarget::webview_window(LABEL), SCHEDULE_EVENT, schedule)?;
    }
    Ok(())
}

#[tauri::command]
pub fn tray_snapshot(window: WebviewWindow) -> Result<Presentation, String> {
    check_popup(&window)?;
    Ok(window
        .state::<Mutex<TrayPopup>>()
        .lock()
        .unwrap()
        .presentation(window.app_handle()))
}

#[tauri::command]
pub async fn tray_layout(
    window: WebviewWindow,
    id: u32,
    height: u32,
    flyout: bool,
) -> Result<(), String> {
    check_popup(&window)?;
    let owned = window.clone();
    let (send, receive) = tokio::sync::oneshot::channel();
    window
        .run_on_main_thread(move || {
            let result = layout(&owned, id, height, flyout);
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

fn layout(window: &WebviewWindow, id: u32, height: u32, flyout: bool) -> tauri::Result<()> {
    let state = window.state::<Mutex<TrayPopup>>();
    let Some(anchor) = state.lock().unwrap().anchor_for(id) else {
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
                focus::start(window, opening, id)?;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tray_looks_past_distant_deleted_slots_and_keeps_running_overnights() {
        let data = serde_json::from_value(serde_json::json!({
            "schedule": {
                "activities": [{"id":"a","name":"Study","color":"#428fdf"}],
                "blocks": [],
                "series": [{
                    "id":"r", "firstDay":1, "deletedDays":[705],
                    "template":{"id":"seed","activityId":"a","start":0,"end":60,"color":"#428fdf"},
                    "periods":[{"unit":"weeks","weekdays":[2],"interval":100,"anchorDay":5,"fromDay":5,
                        "untilDay":1405,"minute":1410,"duration":60}]
                }]
            }, "preferences": {"clock":"12"}
        })).unwrap();
        let schedule = schedule_at(&data, 6 * 1440);
        assert_eq!(schedule.blocks.len(), 2);
        assert_eq!(schedule.blocks[0].id, "repeat:r:5");
        assert_eq!(schedule.blocks[1].id, "repeat:r:1405");
        assert_eq!(schedule.blocks[1].name, "Study");
        assert_eq!(schedule_at(&data, 6 * 1440 + 30).blocks.len(), 1);
        assert!(schedule_at(&data, 1406 * 1440 + 30).blocks.is_empty());
    }

    #[test]
    fn a_late_layout_cannot_reopen_a_hidden_popup_or_move_its_next_opening() {
        let mut popup = TrayPopup::default();
        let anchor = Anchor::new(PhysicalPosition::new(100.0, 100.0), None);
        let first = popup.begin_open(anchor);
        assert!(popup.anchor_for(first).is_some());

        popup.end_open();
        assert!(popup.anchor_for(first).is_none());

        let second = popup.begin_open(anchor);
        assert_ne!(first, second);
        assert!(popup.anchor_for(first).is_none());
        assert!(popup.anchor_for(second).is_some());
    }
}
