#[cfg(windows)]
use tauri::tray::{MouseButton, MouseButtonState, TrayIconEvent};
use tauri::{
    menu::{Menu, MenuItem, PredefinedMenuItem},
    tray::TrayIconBuilder,
    AppHandle,
};

use super::{queue_open, quit_app};
#[cfg(windows)]
use crate::spike_log::record;

pub(crate) mod popup;

const ID: &str = "dawkly-tray";

pub(super) fn install(app: &AppHandle) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open timetable", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let separator = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &separator, &quit])?;
    let builder = TrayIconBuilder::with_id(ID)
        .icon(app.default_window_icon().expect("bundled app icon").clone())
        .tooltip("Dawkly")
        .menu(&menu)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => queue_open(app, "tray"),
            "quit" => quit_app(app),
            _ => {}
        });
    #[cfg(windows)]
    let builder = builder
        .show_menu_on_left_click(false)
        .show_menu_on_right_click(false)
        .on_tray_icon_event(|tray, event| {
            let TrayIconEvent::Click {
                button,
                button_state: MouseButtonState::Up,
                position,
                ..
            } = event
            else {
                return;
            };
            let app = tray.app_handle();
            match button {
                MouseButton::Left => queue_open(app, "tray-left"),
                MouseButton::Right => {
                    record(app, format_args!("tray_popup_request"));
                    let owned = app.clone();
                    let fallback = tray.clone();
                    let result = app.run_on_main_thread(move || {
                        if let Err(error) = popup::toggle(&owned, position) {
                            record(&owned, format_args!("tray_popup_failed error={error}"));
                            let _ = fallback.show_menu();
                        }
                    });
                    if let Err(error) = result {
                        record(app, format_args!("tray_popup_failed error={error}"));
                    }
                }
                _ => {}
            }
        });
    builder.build(app)?;
    Ok(())
}

pub(super) fn is_reachable(app: &AppHandle) -> bool {
    // On Windows a tray handle can outlive Explorer's current taskbar.
    #[cfg(windows)]
    return app
        .tray_by_id(ID)
        .is_some_and(|tray| matches!(tray.rect(), Ok(Some(_))));
    #[cfg(not(windows))]
    return app.tray_by_id(ID).is_some();
}
