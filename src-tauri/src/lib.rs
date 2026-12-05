mod close_policy;
mod desktop;
mod reminder;
mod spike_log;

use std::{path::PathBuf, sync::Mutex, time::Instant};

use close_policy::ClosePolicy;
use reminder::{Delivery, Reminder};
use spike_log::SpikeLog;
use tauri::{AppHandle, Manager, RunEvent};
use tauri_plugin_notification::NotificationExt;

pub fn run() {
    let mut policy = ClosePolicy::Hide;
    let mut no_tray = false;
    let mut log_path: Option<PathBuf> = None;
    let mut args = std::env::args_os().skip(1);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--destroy-on-close") => policy = ClosePolicy::Destroy,
            Some("--no-tray") => no_tray = true,
            Some("--spike-log") => log_path = args.next().map(PathBuf::from),
            _ => {}
        }
    }

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _, _| {
            desktop::queue_open(app, "second-launch");
        }))
        .plugin(tauri_plugin_notification::init())
        .manage(Mutex::new(ReminderTimer::default()))
        .setup(move |app| {
            app.manage(SpikeLog::open(log_path.as_deref())?);
            desktop::setup(app.handle(), policy, no_tray)?;
            Ok(())
        })
        .on_window_event(desktop::window_event)
        .invoke_handler(tauri::generate_handler![
            desktop::window_action,
            desktop::window_caption_appearance,
            desktop::presentation,
            desktop::timetable_ready,
            desktop::timetable_suspended,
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

#[derive(Default)]
struct ReminderTimer {
    reminder: Reminder,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl ReminderTimer {
    fn stop(&mut self) {
        self.reminder.cancel();
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

fn arm_reminder(app: &AppHandle, delivery: Delivery) {
    let handle = app.clone();
    let state = app.state::<Mutex<ReminderTimer>>();
    let mut timer = state.lock().unwrap();
    timer.stop();
    let deadline = timer.reminder.arm(Instant::now(), delivery);
    app.state::<SpikeLog>().record(format_args!(
        "reminder_armed id={} mode={delivery:?}",
        deadline.id
    ));
    timer.task = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep_until(deadline.at.into()).await;
        let owned = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let state = owned.state::<Mutex<ReminderTimer>>();
            let delivery = state
                .lock()
                .unwrap()
                .reminder
                .take_due(deadline.id, Instant::now());
            if let Some(delivery) = delivery {
                owned.state::<SpikeLog>().record(format_args!(
                    "reminder_due id={} mode={delivery:?}",
                    deadline.id
                ));
                deliver_reminder(&owned, deadline.id, delivery);
            }
        });
    }));
}

fn cancel_reminder(app: &AppHandle) {
    app.state::<Mutex<ReminderTimer>>().lock().unwrap().stop();
}

fn deliver_reminder(app: &AppHandle, id: u64, delivery: Delivery) {
    if matches!(delivery, Delivery::Both | Delivery::Toast) {
        let result = app
            .notification()
            .builder()
            .title("Dawkly test reminder")
            .body("This reminder was sent by the desktop app.")
            .show();
        app.state::<SpikeLog>()
            .record(format_args!("toast_request id={id} result={result:?}"));
    }

    if matches!(delivery, Delivery::Both | Delivery::Wav) {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let result = play_chime();
            handle
                .state::<SpikeLog>()
                .record(format_args!("wav_playback id={id} result={result:?}"));
        });
    }
}

fn play_chime() -> Result<(), Box<dyn std::error::Error>> {
    use rodio::{DeviceSinkBuilder, Player};
    use std::io::Cursor;

    let clip = include_bytes!("../assets/spike-chime.wav");
    let stream = DeviceSinkBuilder::open_default_sink()?;
    let player: Player = rodio::play(stream.mixer(), Cursor::new(clip.as_slice()))?;
    player.sleep_until_end();
    Ok(())
}
