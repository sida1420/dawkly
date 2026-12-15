mod desktop;
mod reminder;
mod scheduler;
mod spike_log;
mod startup;
mod workspace;

use std::path::PathBuf;

use desktop::{tray::popup, ClosePolicy};
use reminder::Delivery;
use spike_log::SpikeLog;
use tauri::{Manager, RunEvent};
use workspace::backup;

pub fn run() {
    let mut policy = ClosePolicy::Hide;
    let mut no_tray = false;
    let mut log_path: Option<PathBuf> = None;
    let mut test_reminder = None;
    let mut automatic = false;
    let mut directory = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--destroy-on-close") => policy = ClosePolicy::Destroy,
            Some("--no-tray") => no_tray = true,
            Some("--autostart") => automatic = true,
            Some("--workspace-dir") => directory = args.next().map(PathBuf::from),
            Some("--spike-log") => log_path = args.next().map(PathBuf::from),
            Some("--test-reminder") => test_reminder = Some(Delivery::Both),
            Some("--test-toast") => test_reminder = Some(Delivery::Toast),
            Some("--test-sound" | "--test-chime") => test_reminder = Some(Delivery::Sound),
            _ => {}
        }
    }

    let builder =
        tauri::Builder::default().plugin(tauri_plugin_single_instance::init(|app, args, _| {
            if !args.iter().any(|arg| arg == "--autostart") {
                desktop::queue_open(app, "second-launch");
            }
        }));
    #[cfg(not(windows))]
    let builder = builder.plugin(tauri_plugin_notification::init());

    builder
        .manage(reminder::Runtime::default())
        .manage(scheduler::Runtime::default())
        .manage(backup::Pending::default())
        .setup(move |app| {
            app.manage(SpikeLog::open(log_path.as_deref())?);
            workspace::initialize(app.handle(), directory.as_deref())?;
            #[cfg(windows)]
            app.manage(reminder::NotificationIdentity::new(
                app.handle(),
                directory.as_deref(),
            ));
            startup::initialize(app.handle(), directory.is_some() || test_reminder.is_some());
            desktop::setup(app.handle(), policy, no_tray, automatic)?;
            scheduler::start(app.handle());
            backup::start(app.handle());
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
            popup::tray_snapshot,
            popup::tray_layout,
            popup::tray_action,
            workspace::load_workspace,
            workspace::open_data_folder,
            desktop::open_external_link,
            backup::export_range,
            backup::import_range,
            backup::export_backup,
            backup::preview_backup,
            backup::cancel_restore,
            backup::restore_backup,
            workspace::save_workspace,
            workspace::sync_view,
            workspace::list_sounds,
            workspace::import_reminder_sound,
            startup::startup_registration,
            startup::set_startup_registration,
            scheduler::pending_plan,
            scheduler::finish_plan,
            reminder::preview_reminder_sound,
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
