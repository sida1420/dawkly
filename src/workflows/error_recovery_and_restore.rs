use super::*;

#[test]
fn error_paths_deferred_close_and_restore_preserve_state() {
    with_app(|a| {
        // 1. Failed async commit aborts deferred CloseIntent and keeps History/scores intact.
        send(a, key(Named::Home));
        a.session.data.preferences["unknown"] = true.into();
        let before = a.session.data.clone();
        let grid_before = a.grid.blocks.len();
        let scores_before = a.session.scores.clone();
        let main = window::Id::unique();
        a.main = Some(main);
        let save_task = a.update(Message::Delete);
        assert!(a.session.pending);
        let _ = a.update(Message::Close(main));
        assert!(a.closing.is_some());
        if let Some(mut stream) = into_stream(save_task) {
            while let Some(action) = tokio::runtime::Handle::current().block_on(stream.next()) {
                if let Action::Output(msg) = action {
                    let _ = a.update(msg);
                }
            }
        }
        assert!(!a.session.pending);
        assert!(a.closing.is_none());
        assert!(a.error.is_some());
        assert_eq!(a.session.data, before);
        assert_eq!(a.session.scores, scores_before);
        assert!(!a.session.available(false, false));
        a.session
            .data
            .preferences
            .as_object_mut()
            .unwrap()
            .remove("unknown");
        send(a, Message::Delete);
        assert_eq!(a.grid.blocks.len(), grid_before - 1);

        // 2. FileDone(Ok(Cancel)) and FileDone(Err) abort pending closing (#20 / DEC-WIN-01).
        for result in [Ok(files::Outcome::Cancel), Err("picker failed".into())] {
            a.closing = Some(CloseIntent::Quit);
            let _ = a.update(Message::FileDone(result));
            assert!(a.closing.is_none());
        }

        // 3. Panel::Restore retains archive on error (#4) and clears history/clipboard/planning on Ok.
        let snap = Arc::new(Archive::snapshot(&a.session.store.lock().unwrap()).unwrap());
        let backups = a.session.folder.join("Backups");
        std::fs::write(&backups, b"block recovery dir").unwrap();
        let _ = a.open_editor(Panel::Restore, None);
        a.archive = Some(("Snap".into(), snap.clone()));
        let task = a.update(Message::Save);
        if let Some(mut stream) = into_stream(task) {
            while let Some(action) = tokio::runtime::Handle::current().block_on(stream.next()) {
                if let Action::Output(msg) = action {
                    let _ = a.update(msg);
                }
            }
        }
        assert!(a.error.is_some() && a.archive.is_some());
        std::fs::remove_file(&backups).unwrap();

        a.clipboard = vec![a.grid.blocks[0].clone()];
        a.planning = true;
        send(a, Message::Save);
        assert!(a.archive.is_none() && a.clipboard.is_empty() && !a.planning);
        assert!(!a.session.available(false, false) && !a.session.available(true, false));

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
        let _ = a.update(Message::Cancel);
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
        if let Some(mut stream) = into_stream(close_task) {
            while let Some(action) = tokio::runtime::Handle::current().block_on(stream.next()) {
                if let Action::Output(msg) = action {
                    let _ = a.update(msg);
                }
            }
        }
        assert_eq!(
            a.session
                .data
                .schedule
                .blocks
                .iter()
                .find(|b| b.id == target_id)
                .unwrap()
                .profile
                .note
                .as_deref(),
            Some("Z")
        );
        assert!(!a.session.folder.exists());
        std::fs::create_dir_all(&a.session.folder).unwrap();
    });
}
