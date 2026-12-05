use std::{
    io::Cursor,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rodio::DeviceSinkBuilder;
use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::spike_log::record;

const HOUR_MS: u64 = 3_600_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Both,
    Toast,
    Wav,
}

#[derive(Clone, Copy)]
struct Deadline {
    id: u64,
    at: Instant,
    delivery: Delivery,
}

#[derive(Default)]
struct Reminder {
    next_id: u64,
    pending: Option<Deadline>,
}

impl Reminder {
    fn arm(&mut self, now: Instant, delivery: Delivery) -> Deadline {
        self.next_id += 1;
        let deadline = Deadline {
            id: self.next_id,
            at: now + Duration::from_secs(10),
            delivery,
        };
        self.pending = Some(deadline);
        deadline
    }

    fn take_due(&mut self, id: u64, now: Instant) -> Option<Delivery> {
        let deadline = self.pending?;
        if deadline.id != id || deadline.at > now {
            return None;
        }
        self.pending = None;
        Some(deadline.delivery)
    }

    fn cancel(&mut self) {
        self.pending = None;
    }
}

#[derive(Default)]
pub struct Runtime {
    timer: Mutex<Timer>,
    mute: Mutex<Mute>,
}

#[derive(Default)]
struct Timer {
    reminder: Reminder,
    task: Option<tauri::async_runtime::JoinHandle<()>>,
}

impl Timer {
    fn stop(&mut self) {
        self.reminder.cancel();
        if let Some(task) = self.task.take() {
            task.abort();
        }
    }
}

pub fn arm(app: &AppHandle, delivery: Delivery) {
    let handle = app.clone();
    let runtime = app.state::<Runtime>();
    let mut timer = runtime.timer.lock().unwrap();
    timer.stop();
    let deadline = timer.reminder.arm(Instant::now(), delivery);
    record(
        app,
        format_args!("reminder_armed id={} mode={delivery:?}", deadline.id),
    );
    timer.task = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep_until(deadline.at.into()).await;
        let owned = handle.clone();
        let _ = handle.run_on_main_thread(move || {
            let runtime = owned.state::<Runtime>();
            let delivery = runtime
                .timer
                .lock()
                .unwrap()
                .reminder
                .take_due(deadline.id, Instant::now());
            if let Some(delivery) = delivery {
                record(
                    &owned,
                    format_args!("reminder_due id={} mode={delivery:?}", deadline.id),
                );
                deliver(&owned, deadline.id, delivery);
            }
        });
    }));
}

pub fn cancel(app: &AppHandle) {
    app.state::<Runtime>().timer.lock().unwrap().stop();
}

fn deliver(app: &AppHandle, id: u64, delivery: Delivery) {
    if mute_status(app).muted {
        record(app, format_args!("reminder_muted id={id}"));
        return;
    }
    if matches!(delivery, Delivery::Both | Delivery::Toast) {
        let result = app
            .notification()
            .builder()
            .title("Dawkly test reminder")
            .body("This reminder was sent by the desktop app.")
            .show();
        record(app, format_args!("toast_request id={id} result={result:?}"));
    }
    if matches!(delivery, Delivery::Both | Delivery::Wav) {
        let handle = app.clone();
        tauri::async_runtime::spawn_blocking(move || {
            let result = play_chime();
            record(
                &handle,
                format_args!("wav_playback id={id} result={result:?}"),
            );
        });
    }
}

fn play_chime() -> Result<(), Box<dyn std::error::Error>> {
    let clip = include_bytes!("../assets/spike-chime.wav");
    let stream = DeviceSinkBuilder::open_default_sink()?;
    let player = rodio::play(stream.mixer(), Cursor::new(clip.as_slice()))?;
    player.sleep_until_end();
    Ok(())
}

#[derive(Default)]
enum Mute {
    #[default]
    Off,
    Until(u64),
    UntilResumed,
}

impl Mute {
    fn status(&self, now: u64) -> MuteStatus {
        let (muted, mute_until) = match *self {
            Self::Off => (false, None),
            Self::Until(end) => (now < end, Some(end)),
            Self::UntilResumed => (true, None),
        };
        MuteStatus { muted, mute_until }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MuteStatus {
    pub muted: bool,
    mute_until: Option<u64>,
}

pub enum MuteChoice {
    Hour,
    Tomorrow(Option<u64>),
    UntilResumed,
    Resume,
}

fn epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

pub fn mute_status(app: &AppHandle) -> MuteStatus {
    app.state::<Runtime>()
        .mute
        .lock()
        .unwrap()
        .status(epoch_ms())
}

pub fn set_mute(app: &AppHandle, choice: MuteChoice) -> Result<MuteStatus, &'static str> {
    let now = epoch_ms();
    let mute = match choice {
        MuteChoice::Hour => Mute::Until(now + HOUR_MS),
        MuteChoice::Tomorrow(until) => Mute::Until(
            until
                .filter(|end| *end > now && *end <= now + 26 * HOUR_MS)
                .ok_or("Invalid mute deadline")?,
        ),
        MuteChoice::UntilResumed => Mute::UntilResumed,
        MuteChoice::Resume => Mute::Off,
    };
    let status = mute.status(now);
    *app.state::<Runtime>().mute.lock().unwrap() = mute;
    record(app, format_args!("tray_mute active={}", status.muted));
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rearming_replaces_the_previous_deadline_and_fires_once() {
        let mut reminder = Reminder::default();
        let now = Instant::now();
        let old = reminder.arm(now, Delivery::Toast);
        let newer = reminder.arm(now + Duration::from_secs(2), Delivery::Both);
        assert_eq!(reminder.take_due(old.id, old.at), None);
        assert_eq!(reminder.take_due(newer.id, old.at), None);
        assert_eq!(reminder.take_due(newer.id, newer.at), Some(Delivery::Both));
        assert_eq!(reminder.take_due(newer.id, newer.at), None);
    }

    #[test]
    fn cancellation_discards_pending_delivery() {
        let mut reminder = Reminder::default();
        let pending = reminder.arm(Instant::now(), Delivery::Wav);
        reminder.cancel();
        assert_eq!(reminder.take_due(pending.id, pending.at), None);
    }

    #[test]
    fn temporary_mute_ends_at_its_deadline() {
        assert!(Mute::Until(100).status(99).muted);
        assert!(!Mute::Until(100).status(100).muted);
        assert!(Mute::UntilResumed.status(u64::MAX).muted);
        assert!(!Mute::Off.status(0).muted);
    }
}
