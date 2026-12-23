use super::*;

#[test]
fn returning_to_today_does_not_flash_the_active_blocks() {
    with_app(|app| {
        let week = app.session.current_week();
        send(app, Message::Week(1));
        let _ = app.update(Message::LocateNow);
        assert!(app.grid.cue.is_some());
        let _ = app.update(Message::Week(0));
        assert_eq!(app.grid.week, week);
        assert!(app.grid.cue.is_none());
        assert!(app.grid.selected.is_empty());
    });
}
