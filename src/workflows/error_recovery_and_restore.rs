use super::*;

#[test]
fn error_paths_deferred_close_and_restore_preserve_state() {
    with_app(|a| {
        let main = window::Id::unique();
        a.main = Some(main);
        verify_failed_commit_aborts_close(a, main);
        verify_restore_retains_archive_on_error(a);
        verify_settings_cancel_and_close_autosave(a, main);
    });
}

fn run_task_outputs(a: &mut App, task: Task<Message>) {
    if let Some(mut stream) = into_stream(task) {
        while let Some(action) = tokio::runtime::Handle::current().block_on(stream.next()) {
            if let Action::Output(msg) = action {
                drop(a.update(msg));
            }
        }
    }
}

fn verify_failed_commit_aborts_close(a: &mut App, main: window::Id) {
    // 1. Failed async commit aborts deferred CloseIntent and keeps History/scores intact.
    send(a, key(Named::Home));
    a.session.data.preferences["unknown"] = true.into();
    let before = a.session.data.clone();
    let grid_before = a.grid.blocks.len();
    let scores_before = a.session.scores.clone();
    let save_task = a.update(Message::Delete);
    assert!(a.session.pending);
    drop(a.update(Message::Close(main)));
    assert!(a.closing.is_some());
    run_task_outputs(a, save_task);
    assert!(!a.session.pending);
    assert!(a.closing.is_none());
    assert!(a.error.is_some());
    assert_eq!(a.session.data, before);
    assert_eq!(a.session.scores, scores_before);
    assert!(!a.session.available(false, false));
    if let Some(prefs) = a.session.data.preferences.as_object_mut() {
        prefs.remove("unknown");
    }
    send(a, Message::Delete);
    assert_eq!(a.grid.blocks.len(), grid_before - 1);

    // 2. FileDone(Ok(Cancel)) and FileDone(Err) abort pending closing (#20 / DEC-WIN-01).
    for result in [Ok(files::Outcome::Cancel), Err("picker failed".into())] {
        a.closing = Some(CloseIntent::Quit);
        drop(a.update(Message::FileDone(result)));
        assert!(a.closing.is_none());
    }
}

fn verify_restore_retains_archive_on_error(a: &mut App) {
    // 3. Panel::Restore retains archive on error (#4) and clears history/clipboard/planning on Ok.
    let store = a
        .session
        .store
        .lock()
        .unwrap_or_else(|e| panic!("store lock poisoned: {e}"));
    let snap =
        Arc::new(Archive::snapshot(&store).unwrap_or_else(|e| panic!("snapshot failed: {e}")));
    drop(store);
    let backups = a.session.folder.join("Backups");
    std::fs::write(&backups, b"block recovery dir")
        .unwrap_or_else(|e| panic!("write backup blocker failed: {e}"));
    drop(a.open_editor(Panel::Restore, None));
    a.archive = Some(("Snap".into(), snap));
    let task = a.update(Message::Save);
    run_task_outputs(a, task);
    assert!(a.error.is_some() && a.archive.is_some());
    std::fs::remove_file(&backups).unwrap_or_else(|e| panic!("remove backup blocker failed: {e}"));

    a.clipboard = vec![a.grid.blocks[0].clone()];
    a.planning = true;
    send(a, Message::Save);
    assert!(a.archive.is_none() && a.clipboard.is_empty() && !a.planning);
    assert!(!a.session.available(false, false) && !a.session.available(true, false));
}

fn verify_settings_cancel_and_close_autosave(a: &mut App, main: window::Id) {
    // 4. Settings Cancel with modified planningTime auto-saves (#14) and stays open on validation error.
    send(a, Message::Panel(Panel::Settings));
    send(
        a,
        Message::Field(editor::Field::PlanningTime("07:15".into())),
    );
    send(a, Message::Cancel);
    assert!(a.editor.is_none());
    assert_eq!(a.session.data.preferences["planningTime"], "07:15");
    send(a, Message::Panel(Panel::Settings));
    send(
        a,
        Message::Field(editor::Field::PlanningTime("99:99".into())),
    );
    drop(a.update(Message::Cancel));
    assert!(a.editor.is_some() && a.error.is_some());
    a.cancel();

    // 5. request_close auto-saves Panel::Note & cleans up --demo folder on Quit (#29).
    send(a, key(Named::Home));
    let target_id = a.grid.blocks[a.grid.selected[0]].id.clone();
    send(a, Message::Key(Key::Character("n".into()), Modifiers::CTRL));
    send(
        a,
        Message::Edit(text_editor::Action::Edit(text_editor::Edit::Insert('Z'))),
    );
    let close_task = a.update(Message::Close(main));
    run_task_outputs(a, close_task);
    let saved = a
        .session
        .data
        .schedule
        .blocks
        .iter()
        .find(|b| b.id == target_id)
        .unwrap_or_else(|| panic!("missing saved block {target_id}"));
    assert_eq!(saved.profile.note.as_deref(), Some("Z"));
    assert!(!a.session.folder.exists());
    std::fs::create_dir_all(&a.session.folder)
        .unwrap_or_else(|e| panic!("recreate demo folder failed: {e}"));
}
