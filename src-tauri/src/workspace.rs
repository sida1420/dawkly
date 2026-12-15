pub(crate) mod backup;
use crate::desktop::check_main;
pub use dawkly_core::workspace::{Store, UserSound, Workspace, WorkspaceState};
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Manager, WebviewWindow};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
pub fn initialize(app: &AppHandle, directory: Option<&std::path::Path>) -> Result<()> {
    let directory = match directory {
        Some(path) => path.to_path_buf(),
        None => app.path().app_data_dir()?,
    };
    let lock = dawkly_core::bridge::exclusive(&directory)?;
    app.manage(lock);
    let store = Store::open_directory(std::path::absolute(directory)?)?;
    if !store.is_recovering() && store.metadata::<i64>("workspace-created")?.is_none() {
        store.set_metadata("workspace-created", &chrono::Utc::now().timestamp())?;
    }
    app.manage(Mutex::new(store));
    Ok(())
}

#[derive(Serialize)]
pub struct LoadedWorkspace {
    #[serde(flatten)]
    workspace: Workspace,
    session: Option<String>,
}

#[tauri::command]
pub fn load_workspace(window: WebviewWindow) -> std::result::Result<LoadedWorkspace, String> {
    check_main(&window)?;
    let state = window.state::<WorkspaceState>();
    let store = state.lock().unwrap();
    if store.is_recovering() {
        return Err("Dawkly could not open the timetable. The original data is preserved. Use Settings → Data → Restore backup to recover it.".into());
    }
    let workspace = store.workspace.clone();
    drop(store);
    Ok(LoadedWorkspace {
        workspace,
        session: crate::desktop::saved_session(window.app_handle()),
    })
}

#[tauri::command]
pub fn open_data_folder(window: WebviewWindow) -> std::result::Result<(), String> {
    check_main(&window)?;
    let state = window.state::<WorkspaceState>();
    let folder = state
        .lock()
        .unwrap()
        .folder()
        .map_err(|error| error.to_string())?
        .to_path_buf();
    crate::desktop::open_folder(&window, &folder)
}

#[tauri::command]
pub async fn save_workspace(
    window: WebviewWindow,
    data: Workspace,
) -> std::result::Result<(), String> {
    check_main(&window)?;
    let app = window.app_handle();
    let state = app.state::<WorkspaceState>();
    let mut store = state.lock().unwrap();

    store
        .commit_edit(data, chrono::Local::now())
        .map_err(|error| error.to_string())?;
    crate::desktop::tray::popup::refresh_workspace(app, &store.workspace);
    drop(store);
    crate::scheduler::wake(app);
    Ok(())
}

#[tauri::command]
pub fn sync_view(
    window: WebviewWindow,
    view: Option<dawkly_core::bridge::Timeline>,
    choices: Option<Vec<dawkly_core::workspace::ChoiceSample>>,
    initial: bool,
) -> std::result::Result<(), String> {
    check_main(&window)?;
    let state = window.state::<WorkspaceState>();
    let store = state.lock().unwrap();
    store
        .sync_view(view.as_ref(), choices.as_deref(), initial)
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub fn list_sounds(window: WebviewWindow) -> std::result::Result<Vec<UserSound>, String> {
    check_main(&window)?;

    window
        .state::<WorkspaceState>()
        .lock()
        .unwrap()
        .list_sounds()
        .map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn import_reminder_sound(
    window: WebviewWindow,
    name: String,
    wav: Vec<u8>,
) -> std::result::Result<String, String> {
    check_main(&window)?;

    window
        .state::<WorkspaceState>()
        .lock()
        .unwrap()
        .import_sound(name, wav)
        .map_err(|e| e.to_string())
}
