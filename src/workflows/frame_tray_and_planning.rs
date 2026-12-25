use super::*;

#[test]
fn frame_tray_idle_timers_midnight_mute_planning_and_version_align() {
    verify_dawkly_frame_subclass_and_placement();
    with_app(verify_tray_idle_midnight_and_planning);

    let demo_dir = std::env::temp_dir().join(session::id());
    let mut demo_sess = Session::open_at(demo_dir.clone(), true).unwrap();
    assert!(demo_dir.exists());
    demo_sess.cleanup_demo();
    assert!(!demo_dir.exists());

    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let toml = std::fs::read_to_string(root.join("Cargo.toml")).unwrap();
    let rc = std::fs::read_to_string(root.join("packaging/windows/app.rc")).unwrap();
    let nsi = std::fs::read_to_string(root.join("packaging/windows/installer.nsi")).unwrap();
    assert!(toml.contains("version = \"0.0.2\""));
    assert!(rc.contains("FILEVERSION 0,0,2,0") && rc.contains("PRODUCTVERSION 0,0,2,0"));
    assert!(
        nsi.contains("!define VERSION \"0.0.2\"") && nsi.contains("!define VI_VERSION \"0.0.2.0\"")
    );
}

fn verify_dawkly_frame_subclass_and_placement() {
    // 1. dawkly_frame hidden HWND subclass + placement capture/restore (WIN-01, WIN-02).
    // SAFETY: Creates a temporary `STATIC` HWND on the current thread, passes valid stack-allocated
    // Win32 structs (`RECT`, `MINMAXINFO`, `TITLEBARINFOEX`) to synchronous `SendMessageW` / `dawkly_frame`
    // calls while the window is live, and destroys the window via `DestroyWindow`.
    unsafe {
        use windows_sys::{
            core::w,
            Win32::{Foundation::*, UI::WindowsAndMessaging::*},
        };
        let hwnd = CreateWindowExW(
            0,
            w!("STATIC"),
            std::ptr::null_mut(),
            WS_OVERLAPPEDWINDOW,
            100,
            100,
            800,
            600,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
        );
        assert!(!hwnd.is_null());
        assert!(dawkly_frame::attach(hwnd, (252, 108)));
        assert!(dawkly_frame::integrated(hwnd));
        dawkly_frame::set_insets(hwnd, (0, 108));
        dawkly_frame::set_appearance(hwnd, [0x20, 0x20, 0x24], true);
        let mut wr = RECT::default();
        GetWindowRect(hwnd, &mut wr);
        let lp = |x: i32, y: i32| ((y as isize) << 16) | ((x as u16) as isize);
        assert_eq!(
            SendMessageW(hwnd, WM_NCHITTEST, 0, lp(wr.left + 200, wr.top + 1)) as u32,
            HTTOP
        );
        assert_eq!(
            SendMessageW(hwnd, WM_NCHITTEST, 0, lp(wr.left + 2, wr.top + 1)) as u32,
            HTTOPLEFT
        );
        assert_eq!(
            SendMessageW(hwnd, WM_NCHITTEST, 0, lp(wr.right - 2, wr.top + 1)) as u32,
            HTTOPRIGHT
        );
        let mut mmi = MINMAXINFO::default();
        SendMessageW(
            hwnd,
            WM_GETMINMAXINFO,
            0,
            (&mut mmi as *mut MINMAXINFO) as LPARAM,
        );
        assert!(
            mmi.ptMinTrackSize.x >= dawkly_frame::MIN_WIDTH
                && mmi.ptMinTrackSize.y >= dawkly_frame::MIN_HEIGHT
        );
        let mut rc = RECT {
            left: 0,
            top: 0,
            right: 800,
            bottom: 600,
        };
        SendMessageW(hwnd, WM_NCCALCSIZE, 0, (&mut rc as *mut RECT) as LPARAM);
        assert!(rc.left > 0 && rc.right < 800 && rc.bottom < 600);
        let mut tbi = TITLEBARINFOEX {
            cbSize: std::mem::size_of::<TITLEBARINFOEX>() as u32,
            ..Default::default()
        };
        SendMessageW(
            hwnd,
            WM_GETTITLEBARINFOEX,
            0,
            (&mut tbi as *mut TITLEBARINFOEX) as LPARAM,
        );
        let (norm, max) = dawkly_frame::placement::capture(hwnd)
            .unwrap_or_else(|| panic!("placement capture failed"));
        let restored = dawkly_frame::placement::restore(hwnd, norm, SW_HIDE)
            .unwrap_or_else(|e| panic!("placement restore failed: {e}"));
        assert!(!max && restored);
        assert_ne!(DestroyWindow(hwnd), 0);
    }
}

fn verify_tray_idle_midnight_and_planning(a: &mut App) {
    // 2. Tray-only idle subscriptions, exact midnight mute, tray error banner, planning UI, --demo cleanup, version alignment.
    a.main = None;
    a.popup = None;
    a.overflow = None;
    a.grid.cue = None;
    let _sub = a.subscription();

    send(a, Message::MuteTomorrow);
    let until = a
        .mute_until
        .unwrap_or_else(|| panic!("mute_until should be set"));
    let next_mid = chrono::DateTime::from_timestamp(until, 0)
        .unwrap_or_else(|| panic!("invalid mute timestamp {until}"))
        .with_timezone(&Local);
    assert_eq!(next_mid.format("%H:%M:%S").to_string(), "00:00:00");

    let h_clean = a.tray_height();
    a.error = Some("Audio output unavailable".into());
    assert!(a.tray_height() > h_clean);
    let popup = window::Id::unique();
    a.popup = Some(popup);
    drop(a.tray_view());
    a.popup = None;
    a.error = None;

    let target = a.grid.week / dawkly_core::calendar::DAY + 7;
    send(a, Message::Panel(Panel::Help));
    send(
        a,
        Message::Runtime(runtime::Event::Plan(Some(dawkly_core::scheduler::Prompt {
            target,
            open: true,
            can_snooze: true,
        }))),
    );
    assert_ne!(a.grid.week, target * dawkly_core::calendar::DAY);
    send(a, Message::Cancel);
    send(a, Message::PlanWeek);
    assert!(a.planning && a.grid.week == target * dawkly_core::calendar::DAY);

    let plus = Message::Key(Key::Character("=".into()), Modifiers::CTRL);
    let zero = Message::Key(Key::Character("0".into()), Modifiers::CTRL);
    send(a, plus);
    assert!(a.grid.viewport.zoom() > 1.);
    send(a, zero);
    assert_eq!(a.grid.viewport, timetable::Viewport::default());

    let view = dawkly_core::view_state::Timeline {
        zoom: 2.0,
        minute: 480.0,
        active_range: 1.0,
    };
    a.session
        .store
        .lock()
        .unwrap_or_else(|e| panic!("store lock poisoned: {e}"))
        .sync_view(Some(&view), None)
        .unwrap_or_else(|e| panic!("sync_view failed: {e}"));
    assert_eq!(a.session.load_view(), Some((2.0, 480)));
}
