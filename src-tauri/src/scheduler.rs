use chrono::Local;
pub use dawkly_core::scheduler::{local_day, local_minute, Prompt};
use std::{sync::Mutex, time::Duration};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
#[cfg(all(desktop, not(windows)))]
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Notify;

use crate::{desktop, reminder, spike_log::record, workspace::WorkspaceState};
const PLANNING_TOAST: i32 = 1;
const PLANNING_EVENT: &str = "dawkly://planning-reminder";

#[derive(Default)]
pub struct Runtime {
    changed: Notify,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    prompt: Mutex<Option<Prompt>>,
}

pub fn start(app: &AppHandle) {
    let handle = app.clone();
    *app.state::<Runtime>().task.lock().unwrap() = Some(tauri::async_runtime::spawn(async move {
        let runtime = handle.state::<Runtime>();
        loop {
            let delay = reconcile(&handle);
            let _ = tokio::time::timeout(delay, runtime.changed.notified()).await;
        }
    }));
    #[cfg(all(desktop, not(windows)))]
    {
        let handle = app.clone();
        let _ = app.notification().on_action(move |action| {
            if action.action_id() == "tap"
                && action
                    .notification()
                    .is_some_and(|item| item.id() == PLANNING_TOAST)
            {
                activate_planning(&handle, None);
            }
        });
    }
}

pub fn activate_planning(app: &AppHandle, target: Option<i64>) {
    let prompt = {
        let runtime = app.state::<Runtime>();
        let mut pending = runtime.prompt.lock().unwrap();
        let Some(prompt) = pending
            .as_mut()
            .filter(|item| target.is_none_or(|date| item.target == date))
        else {
            return;
        };
        prompt.open = true;
        prompt.clone()
    };
    let _ = app.emit_to("main", PLANNING_EVENT, &prompt);
    desktop::queue_open(app, "weekly-planning");
}

pub fn wake(app: &AppHandle) {
    app.state::<Runtime>().changed.notify_one();
}

pub fn workspace_replaced(app: &AppHandle) {
    *app.state::<Runtime>().prompt.lock().unwrap() = None;
    wake(app);
}

pub fn stop(app: &AppHandle) {
    if let Some(task) = app.state::<Runtime>().task.lock().unwrap().take() {
        task.abort();
    }
}

fn reconcile(app: &AppHandle) -> Duration {
    let now = Local::now();
    let muted = reminder::mute_status(app).muted;
    let tray_open = desktop::tray::popup::stays_open(app);
    let state = app.state::<WorkspaceState>();
    let mut store = state.lock().unwrap();
    if store.is_recovering() {
        return Duration::from_secs(30);
    }
    if let Err(error) = store.reconcile_history(local_minute(now)) {
        record(app, format_args!("history_save_failed error={error}"));
    }
    if tray_open {
        desktop::tray::popup::refresh_workspace(app, &store.workspace);
    }

    let result = dawkly_core::scheduler::reconcile(&mut store, now, muted);
    drop(store);
    if let Some(error) = result.receipt_error {
        record(app, format_args!("scheduler_receipt_failed error={error}"));
    }
    for delivery in result.deliveries {
        if let Some(body) = delivery.popup {
            reminder::show_notification(app, 0, "Dawkly", body, None, delivery.toast_sound);
        }
        if let Some(sound) = delivery.sound {
            reminder::play_scheduled(app, &sound, delivery.volume);
        }
        record(
            app,
            format_args!("activity_alert delivered={}", delivery.count),
        );
    }
    match result.planning {
        Ok((mut prompt, deliver)) => {
            let runtime = app.state::<Runtime>();
            {
                let mut pending = runtime.prompt.lock().unwrap();
                if let (Some(next), Some(previous)) = (&mut prompt, pending.as_ref()) {
                    next.open |= previous.open && previous.target == next.target;
                }
                *pending = prompt.clone();
            }
            if let Some(prompt) = prompt.filter(|_| deliver) {
                let _ = app.emit_to("main", PLANNING_EVENT, &prompt);
                if prompt.open {
                    desktop::queue_open(app, "weekly-planning");
                } else {
                    reminder::show_notification(
                        app,
                        PLANNING_TOAST,
                        "Plan your week",
                        "Open Dawkly to plan the upcoming week.".into(),
                        Some(prompt.target),
                        false,
                    );
                }
            }
        }
        Err(error) => record(app, format_args!("planning_failed error={error}")),
    }
    result.wait
}

#[tauri::command]
pub fn pending_plan(window: WebviewWindow) -> Result<Option<Prompt>, String> {
    desktop::check_main(&window)?;
    Ok(window.state::<Runtime>().prompt.lock().unwrap().clone())
}

#[tauri::command]
pub fn finish_plan(window: WebviewWindow, target: i64, snooze: bool) -> Result<(), String> {
    desktop::check_main(&window)?;
    let workspace = window.state::<WorkspaceState>();
    let store = workspace.lock().unwrap();
    let now = Local::now();

    dawkly_core::scheduler::finish_plan(&store, target, snooze, now)?;
    *window.state::<Runtime>().prompt.lock().unwrap() = None;
    wake(window.app_handle());
    Ok(())
}
