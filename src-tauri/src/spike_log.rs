use std::{
    fs::{File, OpenOptions},
    io::{self, Write},
    path::Path,
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

pub fn record(app: &AppHandle, message: std::fmt::Arguments<'_>) {
    if let Some(log) = app.try_state::<SpikeLog>() {
        log.record(message);
    }
}

pub struct SpikeLog(Option<Mutex<File>>);

impl SpikeLog {
    pub fn open(path: Option<&Path>) -> io::Result<Self> {
        let file = path
            .map(|path| OpenOptions::new().create(true).append(true).open(path))
            .transpose()?;
        Ok(Self(file.map(Mutex::new)))
    }

    pub fn record(&self, message: std::fmt::Arguments<'_>) {
        if let Some(file) = &self.0 {
            let _ = writeln!(
                file.lock().unwrap(),
                "pid={} tick={} {message}",
                std::process::id(),
                counter()
            );
        }
    }
}

#[cfg(windows)]
fn counter() -> i64 {
    use windows_sys::Win32::System::Performance::QueryPerformanceCounter;
    let mut ticks = 0;
    // The pointer is valid for the duration of this call.
    let result = unsafe { QueryPerformanceCounter(&mut ticks) };
    if result == 0 {
        -1
    } else {
        ticks
    }
}

#[cfg(not(windows))]
fn counter() -> i64 {
    use std::{sync::OnceLock, time::Instant};
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    EPOCH.get_or_init(Instant::now).elapsed().as_nanos() as i64
}
