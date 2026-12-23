//! Exercise the real editor/update path, including asynchronous SQLite commits.
use super::*;
use iced::futures::StreamExt;
use iced::keyboard::{key::Named, Key, Modifiers};
use iced_runtime::{task::into_stream, Action};

pub(crate) fn with_app(test: impl FnOnce(&mut App)) {
    let dir = std::env::temp_dir().join(session::id());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _enter = rt.enter();
    let (mut app, _) = start(Session::open_at(dir.clone(), true).unwrap(), Task::none());
    test(&mut app);
    drop(app);
    std::fs::remove_dir_all(dir).unwrap();
}
fn send(app: &mut App, msg: Message) {
    let task = app.update(msg);
    drain(app, task);
}
fn drain(app: &mut App, task: Task<Message>) {
    if let Some(mut stream) = into_stream(task) {
        while let Some(action) = tokio::runtime::Handle::current().block_on(stream.next()) {
            if let Action::Output(msg) = action {
                send(app, msg);
            }
        }
    }
    assert!(!app.session.pending);
    assert!(app.error.is_none(), "{:?}", app.error);
}
fn key(k: Named) -> Message {
    Message::Key(Key::Named(k), Modifiers::empty())
}

mod editing;
mod error_recovery_and_restore;
mod frame_tray_and_planning;
mod picker_clipboard_and_editors;
mod planning;
mod recovery;
mod settings;
mod tray;
mod undo;
