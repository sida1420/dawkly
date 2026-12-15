use crate::{spike_log::record, workspace::WorkspaceState};
use dawkly_frame::placement;
use serde::{Deserialize, Serialize};
use std::{io, sync::Mutex, time::Duration};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsWindowVisible, SW_HIDE},
};

const KEY: &str = "window-placement";

#[derive(Clone, Copy, Deserialize, PartialEq, Serialize)]
struct Placement {
    normal: [i32; 4],
    maximized: bool,
}

#[derive(Default)]
pub(super) struct Tracker(Mutex<Tracking>);

#[derive(Default)]
struct Tracking {
    latest: Option<Placement>,
    saved: Option<Placement>,
    pending: bool,
}

impl Tracker {
    pub fn load(app: &AppHandle) -> Self {
        let state = app.state::<WorkspaceState>();
        let saved = state.lock().unwrap().metadata(KEY).unwrap_or_else(|error| {
            record(
                app,
                format_args!("window_placement_read_failed error={error}"),
            );
            None
        });
        Self(Mutex::new(Tracking {
            latest: saved,
            saved,
            pending: false,
        }))
    }

    pub fn restore(&self, hwnd: HWND) -> io::Result<bool> {
        let Some(placement) = self.0.lock().unwrap().latest else {
            return Ok(false);
        };
        let restored = unsafe { placement::restore(hwnd, placement.normal, SW_HIDE) }?;
        Ok(restored && placement.maximized)
    }

    pub fn observe(&self, app: &AppHandle, hwnd: HWND) {
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return;
        }
        let Some((normal, maximized)) = (unsafe { placement::capture(hwnd) }) else {
            return;
        };
        let placement = Placement { normal, maximized };
        let mut track = self.0.lock().unwrap();
        track.latest = Some(placement);
        if track.pending || track.latest == track.saved {
            return;
        }
        track.pending = true;
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(350)).await;
            app.state::<super::Desktop>().placement.flush(&app);
        });
    }

    pub fn flush(&self, app: &AppHandle) {
        let mut track = self.0.lock().unwrap();
        track.pending = false;
        if track.latest == track.saved {
            return;
        }
        let workspace = app.state::<WorkspaceState>();
        let result = workspace.lock().unwrap().set_metadata(KEY, &track.latest);
        match result {
            Ok(()) => track.saved = track.latest,
            Err(error) => record(
                app,
                format_args!("window_placement_write_failed error={error}"),
            ),
        }
    }
}
