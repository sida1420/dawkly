use super::*;
use iced::futures::StreamExt;

#[test]
fn runtime_start_demo_skips_loop_and_check_handles_recovery_and_play_errors() {
    let dir = std::env::temp_dir().join(crate::session::id());
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let _guard = rt.enter();
    let demo_session = Session::open_at(dir.clone(), true).unwrap();
    let (_rt_demo, task) = Runtime::start(&demo_session);
    assert!(iced_runtime::task::into_stream(task).is_none());
    drop(demo_session);
    let _ = std::fs::remove_dir_all(&dir);

    let rec_dir = std::env::temp_dir().join(crate::session::id());
    std::fs::create_dir_all(&rec_dir).unwrap();
    std::fs::write(rec_dir.join("timetable.sqlite3"), b"corrupt").unwrap();
    let rec_session = Session::open_at(rec_dir.clone(), false).unwrap();
    let (tx, _rx) = iced::futures::channel::mpsc::channel(4);
    let (wait, events) = check(&rec_session.store, false, true, tx).unwrap();
    assert_eq!(wait, Duration::from_secs(30));
    assert!(events.is_empty());
    assert!(play(&rec_session.store, "bogus", 50).is_err());
    assert!(play(&rec_session.store, "custom:99", 50).is_err());

    let real_dir = std::env::temp_dir().join(crate::session::id());
    let real_session = Session::open_at(real_dir.clone(), false).unwrap();
    let (runtime, task) = Runtime::start(&real_session);
    runtime.wake(true, Some(Local::now().timestamp() - 1));
    let mut stream = iced_runtime::task::into_stream(task).unwrap();
    let got = rt.block_on(async {
        tokio::time::timeout(Duration::from_secs(2), stream.next())
            .await
            .ok()
            .flatten()
    });
    assert!(matches!(
        got,
        Some(iced_runtime::Action::Output(Message::Runtime(
            Event::Unmuted
        )))
    ));
    drop((runtime, real_session, rec_session));
    let _ = std::fs::remove_dir_all(&rec_dir);
    let _ = std::fs::remove_dir_all(&real_dir);
}
