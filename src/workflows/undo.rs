use super::*;

#[test]
fn library_undo_is_scoped_and_picker_learning_follows_history() {
    with_app(|a| {
        send(a, Message::Slot(a.grid.week + 500, false));
        send(a, Message::AddHere);
        send(a, Message::Name("Deep study".into()));
        send(a, Message::ConfirmChoice);
        assert!(a.session.scores.contains_key("deep study"));
        send(a, Message::Panel(Panel::Settings));
        let saved = a.session.data.schedule.activities[0].id.clone();
        send(a, Message::History(false));
        assert!(a.session.data.schedule.activity(&saved).is_some());
        send(a, Message::Library(saved.clone(), false));
        assert_eq!(
            a.session
                .data
                .schedule
                .activity(&saved)
                .unwrap()
                .profile
                .archived,
            Some(true)
        );
        send(a, Message::History(false));
        assert_ne!(
            a.session
                .data
                .schedule
                .activity(&saved)
                .unwrap()
                .profile
                .archived,
            Some(true)
        );
        assert!(a
            .editor
            .as_ref()
            .is_some_and(|e| e.panel == Panel::Settings));
        send(a, Message::Cancel);
        send(a, Message::History(false));
        assert!(!a.session.scores.contains_key("deep study"));
        send(a, Message::History(true));
        assert!(a.session.scores.contains_key("deep study"));
    });
}

#[test]
fn note_cancel_and_commit_preserve_the_reaction_and_support_undo() {
    with_app(|a| {
        send(a, key(Named::Home));
        let i = a.grid.selected[0];
        send(a, Message::Context(i));
        send(a, Message::React("👍".into()));
        let before = a.grid.blocks[i].clone();
        assert_eq!(before.profile.reaction.as_deref(), Some("👍"));
        let corner = timetable::Corner(i, a.grid.week);
        let open = |app: &mut App| {
            send(app, Message::CornerEdit(corner, false));
            assert!(app.editor.is_none());
            send(app, Message::CornerEdit(corner, false));
            assert_eq!(app.editor.as_ref().unwrap().panel, Panel::Note);
        };
        let insert = |c| Message::Edit(text_editor::Action::Edit(text_editor::Edit::Insert(c)));
        open(a);
        send(a, insert('X'));
        send(a, key(Named::Escape));
        assert_eq!(a.grid.blocks[i], before);
        open(a);
        for c in "Bring notes 📚".chars() {
            send(a, insert(c));
        }
        send(a, Message::Save);
        assert_eq!(
            a.grid.blocks[i].profile.note.as_deref(),
            Some("Bring notes 📚")
        );
        assert_eq!(a.grid.blocks[i].profile.reaction, before.profile.reaction);
        send(a, Message::Hover(Some(corner), Some(corner)));
        send(a, Message::CornerEdit(corner, true));
        send(a, Message::CornerEdit(corner, true));
        assert_eq!(a.editor.as_ref().unwrap().panel, Panel::Emoji);
        assert!(a.grid.corner.is_none());
        send(a, Message::Cancel);
        open(a);
        assert_eq!(a.editor.as_ref().unwrap().note.text(), "Bring notes 📚");
        send(a, Message::Cancel);
        send(a, Message::History(false));
        assert_eq!(a.grid.blocks[i], before);
    });
}
