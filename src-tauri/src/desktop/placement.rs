use std::{io, mem::size_of, ptr::null_mut, sync::Mutex, time::Duration};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST},
    UI::WindowsAndMessaging::{
        GetWindowPlacement, GetWindowRect, IsIconic, IsWindowVisible, SetWindowPlacement,
        SetWindowPos, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWMAXIMIZED, WINDOWPLACEMENT,
        WPF_RESTORETOMAXIMIZED,
    },
};

use crate::{spike_log::record, workspace::WorkspaceState};

const KEY: &str = "window-placement";

fn usable([left, top, right, bottom]: [i32; 4]) -> bool {
    right.saturating_sub(left) >= super::MIN_WIDTH
        && bottom.saturating_sub(top) >= super::MIN_HEIGHT
}

#[test]
fn rejects_caption_sized_bounds_but_accepts_negative_monitor_coordinates() {
    assert!(!usable([1107, 517, 1306, 551]));
    assert!(!usable([0, 0, 1000, 34]));
    assert!(usable([-640, -460, 0, 0]));
}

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
        let [left, top, right, bottom] = placement.normal;
        if !usable(placement.normal) {
            return Ok(false);
        }
        // Normal bounds are workspace coordinates. Let Windows translate them to the current monitor.
        let bounds = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            showCmd: SW_HIDE as u32,
            rcNormalPosition: RECT {
                left,
                top,
                right,
                bottom,
            },
            ..Default::default()
        };
        if unsafe { SetWindowPlacement(hwnd, &bounds) } == 0 {
            return Err(io::Error::last_os_error());
        }
        clamp_to_work_area(hwnd)?;
        Ok(placement.maximized)
    }

    pub fn observe(&self, app: &AppHandle, hwnd: HWND) {
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return;
        }
        let mut bounds = WINDOWPLACEMENT {
            length: size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(hwnd, &mut bounds) } == 0 {
            return;
        }
        let RECT {
            left,
            top,
            right,
            bottom,
        } = bounds.rcNormalPosition;
        if !usable([left, top, right, bottom]) {
            return;
        }
        let maximized = bounds.showCmd == SW_SHOWMAXIMIZED as u32
            || (unsafe { IsIconic(hwnd) } != 0 && bounds.flags & WPF_RESTORETOMAXIMIZED != 0);
        let placement = Placement {
            normal: [left, top, right, bottom],
            maximized,
        };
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

fn clamp_to_work_area(hwnd: HWND) -> io::Result<()> {
    let monitor = unsafe { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let mut rect = RECT::default();
    if unsafe { GetMonitorInfoW(monitor, &mut info) } == 0
        || unsafe { GetWindowRect(hwnd, &mut rect) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    let work = info.rcWork;
    let width = (rect.right - rect.left).min(work.right - work.left);
    let height = (rect.bottom - rect.top).min(work.bottom - work.top);
    let left = rect.left.clamp(work.left, work.right - width);
    let top = rect.top.clamp(work.top, work.bottom - height);
    if [left, top, left + width, top + height] != [rect.left, rect.top, rect.right, rect.bottom]
        && unsafe {
            SetWindowPos(
                hwnd,
                null_mut(),
                left,
                top,
                width,
                height,
                SWP_NOACTIVATE | SWP_NOZORDER,
            )
        } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
