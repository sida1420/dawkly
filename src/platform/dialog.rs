//! Native modal file picker, owned by the live Iced window.
use std::{ffi::OsString, os::windows::ffi::OsStringExt, path::PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::*;

pub fn choose(
    owner: isize,
    label: &str,
    ext: &str,
    suggested: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    if owner == 0 {
        return Err("Window is not ready.".into());
    }
    let filter: Vec<u16> = format!("{label} (*.{ext})\0*.{ext}\0\0")
        .encode_utf16()
        .collect();
    let extension: Vec<u16> = ext.encode_utf16().chain([0]).collect();
    let mut path = vec![0u16; 32768];
    if let Some(name) = suggested {
        for (dst, src) in path.iter_mut().zip(name.encode_utf16()) {
            *dst = src;
        }
    }
    let mut params = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner as _,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrDefExt: extension.as_ptr(),
        nFilterIndex: 1,
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_HIDEREADONLY
            | if suggested.is_some() {
                OFN_OVERWRITEPROMPT
            } else {
                OFN_FILEMUSTEXIST
            },
        ..Default::default()
    };
    // The buffers above remain live for the entire synchronous dialog.
    // SAFETY: `params` has `lStructSize` set and `filter`, `extension`, and `path` are
    // null-terminated UTF-16 buffers that remain valid for the entire synchronous call.
    let result = unsafe {
        if suggested.is_some() {
            GetSaveFileNameW(&mut params)
        } else {
            GetOpenFileNameW(&mut params)
        }
    };
    if result == 0 {
        // SAFETY: `CommDlgExtendedError` reads thread-local common dialog status with no pointers.
        return match unsafe { CommDlgExtendedError() } {
            0 => Ok(None),
            n => Err(format!("Windows file dialog failed ({n}).")),
        };
    }
    let end = path
        .iter()
        .position(|c| *c == 0)
        .ok_or("Invalid file path")?;
    Ok(Some(PathBuf::from(OsString::from_wide(&path[..end]))))
}
