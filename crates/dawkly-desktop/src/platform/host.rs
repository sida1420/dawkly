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

pub fn registration(change: Option<bool>) -> Result<bool, String> {
    if !installed() {
        return Ok(false);
    }
    dawkly_startup::registration("Dawkly Iced Preview", change)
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

// Hide while the custom caption is still attached. Otherwise Windows can
// snapshot the restored native frame for its closing animation.
pub fn hide_before_destroy(handle: isize) {
    if handle != 0 {
        unsafe { ShowWindow(handle as HWND, SW_HIDE) };
    }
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
