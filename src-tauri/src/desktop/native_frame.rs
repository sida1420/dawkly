pub use dawkly_frame::{take_shift_close, HEIGHT_DIP};
use tauri::WebviewWindow;
use windows_sys::Win32::Foundation::HWND;

pub fn install(window: &WebviewWindow) -> tauri::Result<()> {
    let root = window.hwnd()?.0 as usize;
    window.with_webview(move |webview| {
        let mut container = Default::default();
        // The controller and both HWNDs belong to the GUI thread running this callback.
        if unsafe { webview.controller().ParentWindow(&mut container) }.is_ok() {
            unsafe { dawkly_frame::attach(root as HWND, container.0, (0, 0)) };
        }
    })
}

pub fn is_integrated(window: &WebviewWindow) -> bool {
    window
        .hwnd()
        .is_ok_and(|handle| unsafe { dawkly_frame::integrated(handle.0) })
}

pub fn show_system_menu(window: &WebviewWindow) {
    if let Ok(root) = window.hwnd() {
        unsafe { dawkly_frame::show_system_menu(root.0) };
    }
}

pub fn set_appearance(
    window: &WebviewWindow,
    [r, g, b]: [u8; 3],
    dark: bool,
    theme: Option<tauri::Theme>,
) {
    let Ok(root) = window.hwnd() else { return };
    if !is_integrated(window) {
        return;
    }
    unsafe { dawkly_frame::set_appearance(root.0, [r, g, b], dark) }
    let _ = window.set_theme(theme);
    let _ = window.set_background_color(Some(tauri::window::Color(r, g, b, 255)));
}
