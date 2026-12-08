use std::{
    io::Cursor,
    sync::Mutex,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use rodio::DeviceSinkBuilder;
use serde::Serialize;
use tauri::{AppHandle, Manager};
#[cfg(not(windows))]
use tauri_plugin_notification::NotificationExt;

use crate::spike_log::record;

const HOUR_MS: u64 = 3_600_000;
pub const WINDOWS_DEFAULT: &str = "windows-default";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Delivery {
    Both,
    Toast,
    Sound,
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
    audio: Mutex<()>,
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
        show_notification(
            app,
            0,
            "Dawkly test reminder",
            "This reminder was sent by the desktop app.".into(),
            None,
            delivery == Delivery::Both,
        );
    }
    if delivery == Delivery::Sound {
        play_scheduled(app, WINDOWS_DEFAULT, 100);
    }
}

#[cfg(not(windows))]
pub fn show_notification(
    app: &AppHandle,
    id: i32,
    title: &str,
    body: String,
    _: Option<i64>,
    _: bool,
) {
    let result = app
        .notification()
        .builder()
        .id(id)
        .title(title)
        .body(body)
        .show();
    record(
        app,
        format_args!("scheduled_toast id={id} result={result:?}"),
    );
}

#[cfg(windows)]
pub struct NotificationIdentity {
    id: String,
    directory: Option<std::path::PathBuf>,
    registered: Mutex<bool>,
}

#[cfg(windows)]
impl NotificationIdentity {
    pub fn new(app: &AppHandle, isolated: Option<&std::path::Path>) -> Self {
        let mut id = app.config().identifier.clone();
        if isolated.is_some() {
            id.push_str(".Diagnostics");
        }
        Self {
            id,
            directory: isolated
                .map(std::path::Path::to_path_buf)
                .or_else(|| app.path().app_local_data_dir().ok()),
            registered: Mutex::new(false),
        }
    }

    fn register(&self) -> Result<(), Box<dyn std::error::Error>> {
        let mut registered = self.registered.lock().unwrap();
        if !*registered {
            let directory = self
                .directory
                .as_ref()
                .ok_or("Missing notification icon directory.")?;
            let icon = directory.join("notification-icon.png");
            std::fs::create_dir_all(directory)?;
            std::fs::write(&icon, include_bytes!("../icons/icon.png"))?;
            let key = windows_registry::CURRENT_USER
                .create(format!(r"Software\Classes\AppUserModelId\{}", self.id))?;
            key.set_string("DisplayName", "Dawkly")?;
            key.set_string("IconBackgroundColor", "0")?;
            key.set_hstring("IconUri", &icon.as_path().into())?;
            *registered = true;
        }
        Ok(())
    }
}

#[cfg(windows)]
pub fn show_notification(
    app: &AppHandle,
    id: i32,
    title: &str,
    body: String,
    target: Option<i64>,
    default_sound: bool,
) {
    let app = app.clone();
    let title = title.to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        let identity = app.state::<NotificationIdentity>();
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            identity.register()?;
            let mut toast = tauri_winrt_notification::Toast::new(&identity.id)
                .title(&title)
                .text1(&body)
                .sound(default_sound.then_some(tauri_winrt_notification::Sound::Reminder));
            if let Some(target) = target {
                let handle = app.clone();
                toast = toast.on_activated(move |_| {
                    crate::scheduler::activate_planning(&handle, Some(target));
                    Ok(())
                });
            }
            toast.show()?;
            Ok(())
        })();
        record(
            &app,
            format_args!("scheduled_toast id={id} result={result:?} default_sound={default_sound}"),
        );
    });
}

pub fn play_scheduled(app: &AppHandle, sound: &str, volume: u8) {
    let windows_default = sound == WINDOWS_DEFAULT;
    let custom = sound
        .strip_prefix("custom:")
        .filter(|_| volume != 0)
        .and_then(|id| id.parse().ok())
        .and_then(|id| {
            app.state::<crate::workspace::WorkspaceState>()
                .lock()
                .unwrap()
                .sound(id)
                .ok()
        });
    if !windows_default && custom.is_none() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<Runtime>();
        let Ok(_playing) = state.audio.try_lock() else {
            return;
        };
        let result = match custom {
            Some(wav) => play_sound(wav, f32::from(volume.min(100)) / 100.0),
            None => play_windows_default(),
        };
        record(&app, format_args!("scheduled_audio result={result:?}"));
    });
}

#[cfg(windows)]
fn play_windows_default() -> Result<(), Box<dyn std::error::Error>> {
    use std::os::windows::ffi::OsStrExt;
    use windows_registry::CURRENT_USER;
    use windows_sys::{
        core::w,
        Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_FILENAME, SND_NODEFAULT, SND_SYSTEM},
    };
    const SCHEMES: &str = r"AppEvents\Schemes";
    const CURRENT: &str = r"AppEvents\Schemes\Apps\.Default\Notification.Reminder\.Current";
    const NOT_FOUND: i32 = 0x80070002_u32 as i32;
    let flags = SND_NODEFAULT | SND_SYSTEM;
    let play =
        |name, source| unsafe { PlaySoundW(name, std::ptr::null_mut(), flags | source) != 0 };
    if play(w!("Notification.Reminder"), SND_ALIAS) {
        return Ok(());
    }
    match CURRENT_USER
        .open(CURRENT)
        .and_then(|key| key.get_string(""))
    {
        Ok(value) if value.is_empty() => return Ok(()),
        Ok(_) => return Err("Windows could not play the configured reminder sound.".into()),
        Err(error) if error.code().0 == NOT_FOUND => {}
        Err(error) => return Err(error.into()),
    }
    if CURRENT_USER
        .open(SCHEMES)
        .and_then(|key| key.get_string(""))
        .is_ok_and(|name| name == ".None")
    {
        return Ok(());
    }
    // Windows can have a default sound before the profile has written a per-event setting.
    let system = std::env::var_os("SystemRoot").ok_or("Missing Windows system directory.")?;
    let file = std::path::PathBuf::from(system).join(r"Media\Windows Notify Calendar.wav");
    let file: Vec<u16> = file
        .as_os_str()
        .encode_wide()
        .chain(std::iter::once(0))
        .collect();
    if !play(file.as_ptr(), SND_FILENAME) {
        return Err("Windows could not play the default reminder sound.".into());
    }
    Ok(())
}

#[cfg(not(windows))]
fn play_windows_default() -> Result<(), Box<dyn std::error::Error>> {
    Err("Windows notification audio is unavailable on this platform.".into())
}

fn play_sound(clip: Vec<u8>, volume: f32) -> Result<(), Box<dyn std::error::Error>> {
    let output = DeviceSinkBuilder::open_default_sink()?;
    let player = rodio::Player::connect_new(output.mixer());
    player.set_volume(volume);
    player.append(rodio::Decoder::try_from(Cursor::new(clip))?);
    player.sleep_until_end();
    Ok(())
}

#[tauri::command]
pub fn preview_reminder_sound(
    window: tauri::WebviewWindow,
    sound: String,
    volume: u8,
) -> Result<(), String> {
    crate::desktop::check_main(&window)?;
    play_scheduled(window.app_handle(), &sound, volume);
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
    crate::scheduler::wake(app);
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
        let pending = reminder.arm(Instant::now(), Delivery::Sound);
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
