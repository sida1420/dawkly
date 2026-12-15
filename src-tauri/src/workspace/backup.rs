use super::{Result, WorkspaceState};
use crate::{desktop, scheduler, spike_log::record};
use chrono::Local;
use dawkly_core::workspace::backup::*;
use desktop::backup_dialog::{choose, FileKind};
use std::{fs::File, io::Write, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager, WebviewWindow};
#[derive(Default)]
pub struct Pending(Mutex<Option<Archive>>);

async fn run_file_work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T> + Send + 'static,
) -> std::result::Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || work().map_err(|error| error.to_string()))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn export_range(
    window: WebviewWindow,
    json: String,
) -> std::result::Result<bool, String> {
    desktop::check_main(&window)?;
    check_range_size(json.len() as u64).map_err(|error| error.to_string())?;
    let Some(path) = choose(&window, FileKind::Range, Some("Dawkly range.json".into())).await?
    else {
        return Ok(false);
    };
    run_file_work(move || {
        check_file(&path, "json")?;
        write_file(&path, |file| Ok(file.write_all(json.as_bytes())?))?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn import_range(window: WebviewWindow) -> std::result::Result<Option<String>, String> {
    desktop::check_main(&window)?;
    let Some(path) = choose(&window, FileKind::Range, None).await? else {
        return Ok(None);
    };
    run_file_work(move || read_range(&path).map(Some)).await
}

#[tauri::command]
pub async fn export_backup(window: WebviewWindow) -> std::result::Result<bool, String> {
    desktop::check_main(&window)?;
    let name = format!("Dawkly-{}.dawkly", Local::now().format("%Y-%m-%d"));
    let Some(file) = choose(&window, FileKind::Backup, Some(name)).await? else {
        return Ok(false);
    };
    let app = window.app_handle().clone();
    run_file_work(move || {
        check_file(&file, "dawkly")?;
        let state = app.state::<WorkspaceState>();
        let archive = {
            let store = state.lock().unwrap();
            if store.is_recovering() {
                return Err("Restore a backup before exporting the timetable.".into());
            }
            Archive::snapshot(&store)?
        };
        archive.write_file(&file)?;
        Ok(true)
    })
    .await
}

#[tauri::command]
pub async fn preview_backup(window: WebviewWindow) -> std::result::Result<Option<Preview>, String> {
    desktop::check_main(&window)?;
    *window.state::<Pending>().0.lock().unwrap() = None;
    let Some(path) = choose(&window, FileKind::Backup, None).await? else {
        return Ok(None);
    };
    let app = window.app_handle().clone();
    run_file_work(move || {
        check_file(&path, "dawkly")?;
        let archive = Archive::read(File::open(&path)?)?;
        let preview = archive.preview(&path);
        *app.state::<Pending>().0.lock().unwrap() = Some(archive);
        Ok(Some(preview))
    })
    .await
}

#[tauri::command]
pub fn cancel_restore(window: WebviewWindow) -> std::result::Result<(), String> {
    desktop::check_main(&window)?;
    *window.state::<Pending>().0.lock().unwrap() = None;
    Ok(())
}

#[tauri::command]
pub async fn restore_backup(window: WebviewWindow) -> std::result::Result<Restored, String> {
    desktop::check_main(&window)?;
    let app = window.app_handle().clone();
    run_file_work(move || {
        let state = app.state::<Pending>();
        let mut pending = state.0.lock().unwrap();
        let archive = pending
            .as_ref()
            .ok_or("Choose a backup to restore first.")?;
        let store_state = app.state::<WorkspaceState>();
        let mut store = store_state.lock().unwrap();
        let restored = archive.restore(&mut store)?;
        desktop::tray::popup::refresh_workspace(&app, &store.workspace);
        scheduler::workspace_replaced(&app);

        *pending = None;
        Ok(restored)
    })
    .await
}

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut check = tokio::time::interval(Duration::from_secs(15 * 60));
        check.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            check.tick().await;
            let app = app.clone();
            let _ = tauri::async_runtime::spawn_blocking(move || {
                if let Err(error) =
                    automatic_backup(&app.state::<WorkspaceState>(), Local::now().date_naive())
                {
                    record(&app, format_args!("automatic_backup_failed error={error}"));
                }
            })
            .await;
        }
    });
}
