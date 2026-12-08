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
const LOGIN_NAME: &str = "Dawkly";
#[cfg(windows)]
const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const APPROVAL_KEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
#[cfg(windows)]
const NOT_FOUND: i32 = 0x80070002_u32 as i32;

#[cfg(windows)]
fn platform_registration(change: Option<bool>) -> Result<bool, String> {
    use windows_registry::CURRENT_USER;

    let path = std::env::current_exe().map_err(|error| error.to_string())?;
    let path = path
        .to_str()
        .ok_or("Cannot register this executable path.")?;
    let command = format!("\"{path}\" --autostart");
    let read_entry = || {
        CURRENT_USER
            .open(RUN_KEY)
            .and_then(|key| key.get_string(LOGIN_NAME))
    };
    let owns_entry = || match read_entry() {
        Ok(value) => Ok(value.eq_ignore_ascii_case(&command)),
        Err(error) if error.code().0 == NOT_FOUND => Ok(false),
        Err(error) => Err(error.to_string()),
    };
    match change {
        Some(true) if !owns_entry()? => CURRENT_USER
            .create(RUN_KEY)
            .and_then(|key| key.set_string(LOGIN_NAME, &command))
            .map_err(|error| error.to_string())?,
        Some(false) if owns_entry()? => {
            CURRENT_USER
                .options()
                .write()
                .open(RUN_KEY)
                .and_then(|key| key.remove_value(LOGIN_NAME))
                .map_err(|error| error.to_string())?;
        }
        _ => {}
    }
    if !owns_entry()? {
        return Ok(false);
    }
    // Windows Startup Apps can disable a registered entry. Read its decision without rewriting it.
    match CURRENT_USER
        .open(APPROVAL_KEY)
        .and_then(|key| key.get_value(LOGIN_NAME))
    {
        Ok(value) => Ok(value
            .get(4..12)
            .is_none_or(|timestamp| timestamp.iter().all(|byte| *byte == 0))),
        Err(error) if error.code().0 == NOT_FOUND => Ok(true),
        Err(error) => Err(error.to_string()),
    }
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
