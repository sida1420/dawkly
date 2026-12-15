//! Only an installed preview can own its isolated login registration.
use dawkly_core::workspace::Store;
use serde_json::{json, Value};
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub fn startup_error(error: &str) {
    let message: Vec<u16> = format!("Unable to open the timetable.\n\n{error}\0")
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Dawkly Iced Preview\0".encode_utf16().collect();
    unsafe {
        MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), MB_ICONERROR);
    }
}

pub fn installed() -> bool {
    !std::env::args_os().any(|a| a == "--workspace-dir" || a == "--demo" || a == "--dense")
        && std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("uninstall-iced.exe")))
            .is_some_and(|p| p.is_file())
}
#[cfg(windows)]
const LOGIN_NAME: &str = "Dawkly Iced Preview";
#[cfg(windows)]
const RUN_KEY: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const APPROVAL_KEY: &str =
    r"SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
#[cfg(windows)]
const NOT_FOUND: i32 = 0x80070002_u32 as i32;

#[cfg(windows)]
pub fn registration(change: Option<bool>) -> Result<bool, String> {
    use windows_registry::CURRENT_USER;
    if !installed() {
        return Ok(false);
    }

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
        Some(true) if !owns_entry()? && read_entry().is_ok() => {
            return Err("Another installation owns this startup entry.".into())
        }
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

pub fn show(store: &Store, automatic: bool, tray: bool, day: i64) -> bool {
    if !automatic || !tray || store.is_recovering() {
        return true;
    }
    match store.workspace.preferences["startupMode"].as_str() {
        Some("tray") => false,
        Some("open") => true,
        _ => !store
            .metadata::<Value>("window-intent")
            .ok()
            .flatten()
            .is_some_and(|intent| intent["day"] == day && intent["tray"] == true),
    }
}

pub fn remember(store: &Store, handle: isize, tray: bool, day: i64) {
    if store.is_recovering() || handle == 0 {
        return;
    }
    let _ = store.set_metadata("window-intent", &json!({"day":day,"tray":tray}));
    let Some((normal, maximized)) = (unsafe { dawkly_frame::placement::capture(handle as HWND) })
    else {
        return;
    };
    let _ = store.set_metadata(
        "window-placement",
        &json!({"normal":normal,"maximized":maximized}),
    );
}

pub fn restore(store: &Store, handle: isize) {
    if handle == 0 || store.is_recovering() {
        return;
    }
    let Ok(Some(saved)) = store.metadata::<Value>("window-placement") else {
        return;
    };
    let Ok([left, top, right, bottom]) =
        serde_json::from_value::<[i32; 4]>(saved["normal"].clone())
    else {
        return;
    };
    if right.saturating_sub(left) > 32768 || bottom.saturating_sub(top) > 32768 {
        return;
    }
    let hwnd = handle as HWND;
    unsafe {
        if dawkly_frame::placement::restore(hwnd, [left, top, right, bottom], SW_SHOWNORMAL)
            .unwrap_or(false)
            && saved["maximized"] == true
        {
            ShowWindow(hwnd, SW_MAXIMIZE);
        }
    }
}
