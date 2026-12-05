mod desktop;
mod reminder;
mod spike_log;

use std::path::PathBuf;

use desktop::{tray::popup, ClosePolicy};
use reminder::Delivery;
use spike_log::SpikeLog;
use tauri::{Manager, RunEvent};

pub fn run() {
    let mut policy = ClosePolicy::Hide;
    let mut no_tray = false;
    let mut log_path: Option<PathBuf> = None;
    let mut test_reminder = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--destroy-on-close") => policy = ClosePolicy::Destroy,
            Some("--no-tray") => no_tray = true,
            Some("--spike-log") => log_path = args.next().map(PathBuf::from),
            Some("--test-reminder") => test_reminder = Some(Delivery::Both),
            Some("--test-toast") => test_reminder = Some(Delivery::Toast),
            Some("--test-chime") => test_reminder = Some(Delivery::Wav),
            _ => {}
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            desktop::queue_open(app, "second-launch");
        }))
        .plugin(tauri_plugin_notification::init())
        .manage(reminder::Runtime::default())
        .setup(move |app| {
            app.manage(SpikeLog::open(log_path.as_deref())?);
            desktop::setup(app.handle(), policy, no_tray)?;
            if let Some(delivery) = test_reminder {
                reminder::arm(app.handle(), delivery);
            }
            Ok(())
        })
        .on_window_event(desktop::window_event)
        .invoke_handler(tauri::generate_handler![
            desktop::window_action,
            desktop::window_caption_appearance,
            desktop::presentation,
            desktop::timetable_ready,
            desktop::timetable_suspended,
            popup::sync_tray_schedule,
            popup::tray_snapshot,
            popup::tray_layout,
            popup::tray_action,
        ])
        .build(tauri::generate_context!())
        .expect("could not start Dawkly")
        .run(|app, event| match event {
            RunEvent::ExitRequested { code, api, .. } => {
                if code.is_none() && desktop::retain_after_window_destroy(app) {
                    api.prevent_exit();
                } else {
                    desktop::stop(app);
                }
            }
            RunEvent::Exit => desktop::stop(app),
            _ => {}
        });
}
