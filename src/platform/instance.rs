//! A second launch signals the process that owns this workspace, even with no window.
use crate::Message;
use iced::{futures::channel::mpsc, Task};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
};
use windows_sys::Win32::{
    Foundation::{GetLastError, ERROR_ALREADY_EXISTS, WAIT_OBJECT_0},
    System::Threading::{CreateEventW, SetEvent, WaitForSingleObject, INFINITE},
};

pub fn listen(folder: &Path) -> std::io::Result<Option<Task<Message>>> {
    let mut key = DefaultHasher::new();
    folder
        .canonicalize()?
        .to_string_lossy()
        .to_lowercase()
        .hash(&mut key);
    let name: Vec<_> = format!(r"Local\Dawkly-{:x}", key.finish())
        .encode_utf16()
        .chain([0])
        .collect();
    // An auto-reset event also remembers a request received during startup.
    // SAFETY: `name` is null-terminated UTF-16; if `CreateEventW` returns non-null,
    // `OwnedHandle::from_raw_handle` takes exclusive ownership of that handle.
    let (event, existing) = unsafe {
        let raw = CreateEventW(std::ptr::null(), 0, 0, name.as_ptr());
        if raw.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let exists = GetLastError() == ERROR_ALREADY_EXISTS;
        (OwnedHandle::from_raw_handle(raw), exists)
    };
    if existing {
        if std::env::args_os().any(|s| s == "--autostart") {
            return Ok(None);
        }
        // SAFETY: `event` is a valid `OwnedHandle` for the named event object.
        if unsafe { SetEvent(event.as_raw_handle()) } == 0 {
            return Err(std::io::Error::last_os_error());
        }
        return Ok(None);
    }
    let (tx, rx) = mpsc::unbounded();
    std::thread::Builder::new()
        .name("activation".into())
        .spawn(move || {
            // SAFETY: `event` is owned by this closure and remains a valid `OwnedHandle`.
            while unsafe { WaitForSingleObject(event.as_raw_handle(), INFINITE) } == WAIT_OBJECT_0 {
                if tx.unbounded_send(Message::Open).is_err() {
                    break;
                }
            }
        })?;
    Ok(Some(Task::stream(rx)))
}
