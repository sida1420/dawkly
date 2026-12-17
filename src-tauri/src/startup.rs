use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager, WebviewWindow};

use crate::{
    desktop::check_main, scheduler::local_day, spike_log::record, workspace::WorkspaceState,
};

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Mode {
    Smart,
    Open,
    Tray,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
struct Intent {
    day: i64,
    tray: bool,
}

fn show_window(
    automatic: bool,
    tray_available: bool,
    mode: Mode,
    intent: Option<Intent>,
    today: i64,
) -> bool {
    if !automatic || !tray_available {
        return true;
    }
    match mode {
        Mode::Open => true,
        Mode::Tray => false,
        Mode::Smart => !intent.is_some_and(|intent| intent.day == today && intent.tray),
    }
}

pub fn should_open(app: &AppHandle, automatic: bool, tray_available: bool) -> bool {
    let state = app.state::<WorkspaceState>();
    let store = state.lock().unwrap();
    let mode = store
        .workspace
        .preferences
        .get("startupMode")
        .cloned()
        .and_then(|json| serde_json::from_value(json).ok())
        .unwrap_or(Mode::Smart);
    let intent = store
        .metadata::<Intent>("window-intent")
        .unwrap_or_else(|error| {
            record(app, format_args!("window_intent_read_failed error={error}"));
            None
        });
    show_window(
        automatic,
        tray_available,
        mode,
        intent,
        local_day(chrono::Local::now()),
    )
}

pub fn remember(app: &AppHandle, tray: bool) {
    let intent = Intent {
        day: local_day(chrono::Local::now()),
        tray,
    };
    if let Err(error) = app
        .state::<WorkspaceState>()
        .lock()
        .unwrap()
        .set_metadata("window-intent", &intent)
    {
        record(
            app,
            format_args!("window_intent_write_failed error={error}"),
        );
    }
}

pub struct Registration {
    installed: bool,
}

#[cfg(windows)]
fn platform_registration(change: Option<bool>) -> Result<bool, String> {
    dawkly_startup::registration("Dawkly", change)
}

#[cfg(not(windows))]
fn platform_registration(_: Option<bool>) -> Result<bool, String> {
    Ok(false)
}

pub fn initialize(app: &AppHandle, isolated: bool) {
    // NSIS places the uninstaller alongside the executable. A build-tree or disposable run must
    // not register an executable from that temporary location for future Windows sign-ins.
    let installed = cfg!(windows)
        && !isolated
        && std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(|dir| dir.join("uninstall.exe")))
            .is_some_and(|file| file.is_file());
    app.manage(Registration { installed });
    if !installed
        || app
            .state::<WorkspaceState>()
            .lock()
            .unwrap()
            .is_recovering()
    {
        return;
    }
    let state = app.state::<WorkspaceState>();
    let store = state.lock().unwrap();
    match store.metadata::<bool>("startup-initialized") {
        Ok(Some(_)) => {}
        Ok(None) => {
            let result = platform_registration(Some(true)).and_then(|enabled| {
                if !enabled {
                    return Err("Windows did not register Dawkly.".into());
                }
                store
                    .set_metadata("startup-initialized", &true)
                    .map_err(|error| error.to_string())
            });
            if let Err(error) = result {
                record(app, format_args!("autostart_failed error={error}"));
            }
        }
        Err(error) => record(app, format_args!("autostart_state_failed error={error}")),
    }
}

#[tauri::command]
pub fn startup_registration(window: WebviewWindow) -> Result<Option<bool>, String> {
    check_main(&window)?;
    if !window.state::<Registration>().installed {
        return Ok(None);
    }
    platform_registration(None).map(Some)
}

#[tauri::command]
pub fn set_startup_registration(window: WebviewWindow, enabled: bool) -> Result<bool, String> {
    check_main(&window)?;
    if !window.state::<Registration>().installed {
        return Err("Start at login is available in the Windows installation.".into());
    }
    let actual = platform_registration(Some(enabled))?;
    if actual != enabled {
        return Err("Dawkly is registered. Enable it in Windows Settings → Apps → Startup.".into());
    }
    window
        .state::<WorkspaceState>()
        .lock()
        .unwrap()
        .set_metadata("startup-initialized", &true)
        .map_err(|error| error.to_string())?;
    Ok(actual)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_launch_and_tray_fallback_always_open() {
        assert!(show_window(false, true, Mode::Tray, None, 10));
        assert!(show_window(true, false, Mode::Tray, None, 10));
        assert!(!show_window(true, true, Mode::Tray, None, 10));
        assert!(show_window(
            true,
            true,
            Mode::Open,
            Some(Intent {
                day: 10,
                tray: true
            }),
            10
        ));
    }

    #[test]
    fn smart_startup_uses_only_todays_deliberate_intent() {
        let closed = Some(Intent {
            day: 10,
            tray: true,
        });
        assert!(!show_window(true, true, Mode::Smart, closed, 10));
        assert!(show_window(true, true, Mode::Smart, closed, 11));
        assert!(show_window(
            true,
            true,
            Mode::Smart,
            Some(Intent {
                day: 10,
                tray: false
            }),
            10
        ));
    }
}
