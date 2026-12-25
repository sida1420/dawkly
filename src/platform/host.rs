//! Only the installed application may register at sign-in.
use dawkly_core::workspace::Store;
use serde_json::{json, Value};
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub fn startup_error(error: &str) {
    let message: Vec<u16> = format!("Unable to open the timetable.\n\n{error}\0")
        .encode_utf16()
        .collect();
    let title: Vec<u16> = "Dawkly\0".encode_utf16().collect();
    // SAFETY: `message` and `title` are null-terminated UTF-16 buffers live for the
    // synchronous `MessageBoxW` call, and a null parent `HWND` is valid.
    unsafe {
        MessageBoxW(null_mut(), message.as_ptr(), title.as_ptr(), MB_ICONERROR);
    }
}

pub fn installed() -> bool {
    !std::env::args_os().any(|a| a == "--workspace-dir" || a == "--demo" || a == "--dense")
        && std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("uninstall.exe")))
            .is_some_and(|p| p.is_file())
}

pub use super::startup::Registration;

pub fn registration(change: Option<bool>) -> Result<Registration, String> {
    if !installed() {
        return Ok(Registration::default());
    }
    super::startup::registration(change)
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

pub fn capture_placement(handle: isize) -> Option<([i32; 4], bool)> {
    if handle == 0 {
        return None;
    }
    // SAFETY: `handle` is a non-zero live top-level window `HWND` owned by this thread.
    unsafe { dawkly_frame::placement::capture(handle as HWND) }
}

pub fn remember_captured(store: &Store, tray: bool, day: i64, placement: Option<([i32; 4], bool)>) {
    if store.is_recovering() {
        return;
    }
    drop(store.set_metadata("window-intent", &json!({"day":day,"tray":tray})));
    if let Some((normal, maximized)) = placement {
        drop(store.set_metadata(
            "window-placement",
            &json!({"normal":normal,"maximized":maximized}),
        ));
    }
}

// Hide while the custom caption is still attached. Otherwise Windows can
// snapshot the restored native frame for its closing animation.
pub fn hide_before_destroy(handle: isize) {
    if handle != 0 {
        // SAFETY: `handle` is a non-zero live window `HWND` on the UI thread.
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
    // SAFETY: `hwnd` is a non-zero live top-level window `HWND` owned by this thread
    // and `[left, top, right, bottom]` is bounded.
    unsafe {
        if dawkly_frame::placement::restore(hwnd, [left, top, right, bottom], SW_SHOWNORMAL)
            .unwrap_or(false)
            && saved["maximized"] == true
        {
            ShowWindow(hwnd, SW_MAXIMIZE);
        }
    }
}

#[test]
fn show_and_placement_guards_respect_mode_recovery_and_bounds() {
    let dir = std::env::temp_dir().join(crate::session::id());
    let mut store = Store::open_directory(dir.clone()).unwrap();
    let day = 20_000;
    assert!(show(&store, false, true, day));
    assert!(show(&store, true, false, day));
    assert!(show(&store, true, true, day));
    store
        .set_metadata("window-intent", &json!({"day": day, "tray": true}))
        .unwrap();
    assert!(!show(&store, true, true, day));
    assert!(show(&store, true, true, day + 1));
    store.workspace.preferences["startupMode"] = json!("open");
    assert!(show(&store, true, true, day));
    store.workspace.preferences["startupMode"] = json!("tray");
    assert!(!show(&store, true, true, day + 1));

    // >32768 bounds rejected safely without calling ShowWindow.
    store
        .set_metadata(
            "window-placement",
            &json!({"normal": [0, 0, 40000, 800], "maximized": false}),
        )
        .unwrap();
    restore(&store, 0);
    assert!(capture_placement(0).is_none());
    remember_captured(&store, true, day, None);
    drop(store);
    drop(std::fs::remove_dir_all(dir));
}
