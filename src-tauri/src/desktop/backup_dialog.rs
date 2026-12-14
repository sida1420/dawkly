use std::path::PathBuf;

use tauri::WebviewWindow;

#[derive(Clone, Copy)]
pub enum FileKind {
    Backup,
    Range,
}

pub async fn choose(
    window: &WebviewWindow,
    kind: FileKind,
    suggested_name: Option<String>,
) -> Result<Option<PathBuf>, String> {
    #[cfg(windows)]
    {
        let (send, receive) = tokio::sync::oneshot::channel();
        let owner = window.clone();
        window
            .run_on_main_thread(move || {
                let selected = windows_dialog(&owner, kind, suggested_name.as_deref());
                let _ = send.send(selected);
            })
            .map_err(|error| error.to_string())?;
        receive
            .await
            .map_err(|_| "The file picker closed unexpectedly.".to_string())?
    }
    #[cfg(not(windows))]
    {
        let _ = (window, kind, suggested_name);
        Err("The file picker is currently available on Windows.".into())
    }
}

#[cfg(windows)]
fn windows_dialog(
    window: &WebviewWindow,
    kind: FileKind,
    suggested_name: Option<&str>,
) -> Result<Option<PathBuf>, String> {
    use std::{ffi::OsString, os::windows::ffi::OsStringExt};
    use windows::Win32::{
        System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_INPROC_SERVER},
        UI::Shell::{
            Common::COMDLG_FILTERSPEC, FileOpenDialog, FileSaveDialog, IFileDialog,
            FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST,
            SIGDN_FILESYSPATH,
        },
    };
    use windows_core::{w, HSTRING};

    (|| -> windows::core::Result<Option<PathBuf>> {
        let owner = window.hwnd().map_err(|error| {
            windows::core::Error::new(
                windows::core::HRESULT(0x80004005u32 as i32),
                error.to_string(),
            )
        })?;
        let save = suggested_name.is_some();
        // The Tauri window thread owns the shell dialog and its COM apartment.
        unsafe {
            let dialog: IFileDialog = CoCreateInstance(
                if save {
                    &FileSaveDialog
                } else {
                    &FileOpenDialog
                },
                None,
                CLSCTX_INPROC_SERVER,
            )?;
            let options = dialog.GetOptions()?
                | FOS_FORCEFILESYSTEM
                | FOS_PATHMUSTEXIST
                | if save {
                    FOS_OVERWRITEPROMPT
                } else {
                    FOS_FILEMUSTEXIST
                };
            dialog.SetOptions(options)?;
            let (label, pattern, extension) = match kind {
                FileKind::Backup => (w!("Dawkly backup"), w!("*.dawkly"), w!("dawkly")),
                FileKind::Range => (w!("Dawkly date range"), w!("*.json"), w!("json")),
            };
            dialog.SetFileTypes(&[COMDLG_FILTERSPEC {
                pszName: label,
                pszSpec: pattern,
            }])?;
            dialog.SetDefaultExtension(extension)?;
            if let Some(name) = suggested_name {
                dialog.SetFileName(&HSTRING::from(name))?;
            }
            match dialog.Show(Some(owner)) {
                Ok(()) => {}
                Err(error) if error.code().0 == 0x800704c7u32 as i32 => return Ok(None),
                Err(error) => return Err(error),
            }
            let raw = dialog.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
            let path = PathBuf::from(OsString::from_wide(raw.as_wide()));
            CoTaskMemFree(Some(raw.0.cast()));
            Ok(Some(path))
        }
    })()
    .map_err(|error| format!("Could not open the Windows file picker: {error}"))
}
