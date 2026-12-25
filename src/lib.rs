mod actions;
mod activity_icon;
mod editor;
mod files;
mod keys;
mod platform;
mod runtime;
mod session;
mod style;
mod text_menu;
mod timetable;
mod tray_menu;
mod update;
mod view;
#[cfg(test)]
mod workflows;

use chrono::Local;
use dawkly_core::{
    calendar::WEEK,
    scheduler::local_minute,
    workspace::{backup::Archive, UserSound, Workspace},
};
use editor::{Editor, Panel};
use iced::{keyboard, widget::text_editor, window, Font, Point, Task, Theme};
use session::{Change, Session};
use std::{sync::Arc, time::Instant};
use timetable::Grid;
use tray_icon::TrayIcon;

const COLORS: [&str; 8] = [
    "#578af0", "#9774e6", "#da669b", "#e16b58", "#dc963a", "#56aa84", "#39a4bb", "#8592a9",
];
fn now() -> i64 {
    local_minute(Local::now())
}
fn snap(data: &Workspace) -> i64 {
    data.preferences["snap"]
        .as_i64()
        .filter(|n| (1..=60).contains(n))
        .unwrap_or(15)
}
pub fn run() -> iced::Result {
    iced::daemon(boot, App::update, App::view)
        .settings(iced::Settings {
            default_text_size: iced::Pixels(14.),
            ..Default::default()
        })
        .title(App::title)
        .theme(|app: &App, _| app.theme())
        .font(include_bytes!("../assets/TwemojiCountryFlags.ttf").as_slice())
        .default_font(Font::with_name("Segoe UI"))
        .subscription(App::subscription)
        .run()
}

impl App {
    fn dark(&self) -> bool {
        match self.session.data.preferences["theme"].as_str() {
            Some("light") => false,
            Some("dark") => true,
            _ => !self.light,
        }
    }
    fn theme(&self) -> Theme {
        crate::style::theme(self.dark())
    }
    fn sync_caption(&self) {
        if self.integrated && self.handle != 0 {
            let [r, g, b, _] = self.theme().palette().background.into_rgba8();
            // SAFETY: `self.handle` is the live main HWND owned by the UI event loop thread.
            unsafe { dawkly_frame::set_appearance(self.handle as _, [r, g, b], self.dark()) }
        }
    }
}

enum CloseIntent {
    Tray(window::Id),
    Quit,
}

struct App {
    grid: Grid,
    gesture: Option<timetable::Origin>,
    main: Option<window::Id>,
    popup: Option<window::Id>,
    tray: Option<TrayIcon>,
    session: Session,
    // Committed IDs survive resorting, including duplicate and cross-day moves.
    select_after_save: Vec<String>,
    editor: Option<Editor>,
    library_query: String,
    settings_tab: editor::settings::Tab,
    show_archived: bool,
    error: Option<String>,
    archive: Option<(String, Arc<Archive>)>,
    last: Option<(timetable::ClickTarget, Instant)>,
    clipboard: Vec<dawkly_core::workspace::Block>,
    light: bool,
    handle: isize,
    popup_handle: isize,
    integrated: bool,
    planning: bool,
    copy_hover: bool,
    copy_focus: bool,
    shift: bool,
    sounds: Vec<UserSound>,
    import: Option<Arc<dawkly_core::range::ImportPlan>>,
    startup: bool,
    startup_blocked: bool,
    muted: bool,
    mute_until: Option<i64>,
    popup_anchor: (Point, bool),
    popup_height: f32,
    overflow: Option<isize>,
    tray_focus: Option<usize>,
    mute_menu: bool,
    mute_hover: Option<Instant>,
    runtime: runtime::Runtime,
    closing: Option<CloseIntent>,
}
use editor::settings::Preference;
#[derive(Clone)]
enum Message {
    Init,
    SystemTheme(bool),
    RecreateTray,

    Blur(window::Id),
    Open,
    Popup(Point),
    CheckOverflow,
    Focused(window::Id),
    Close(window::Id),
    Quit,
    Handle(window::Id, isize),
    DisplayScale(window::Id, f32),
    MuteMenu(bool),
    MoreHover(editor::MoreTarget, bool),
    MoreDelay(Instant, bool),
    MenuSize(iced::Size),
    MuteHover(bool),
    ShowMute(Instant),
    Mute(i64),
    MuteTomorrow,
    Startup(bool),
    Planning,
    CopyHover(bool),
    Shift(bool),
    QuickCopy,
    Hover(Option<timetable::Corner>, Option<timetable::Corner>),
    CornerEdit(timetable::Corner, bool),
    PreviewWeek(i64),
    Field(editor::Field),
    Picker(editor::datetime::Input),
    CommitSlider,
    Target(editor::transfer::Input),
    Activity(Option<String>),
    Library(String, bool),
    Remove(String),
    Suggest(String),
    BreakRepeat(String),
    PreviewBreak(Option<String>),
    React(String),
    PreviewSound(String),
    SoundRenameStart(Option<(String, String)>),
    SoundRenameInput(String),
    SoundRenameCommit,
    SoundDelete(String),
    SoundMutated(Option<String>, Result<Option<Workspace>, String>),
    Runtime(runtime::Event),
    PlanWeek,
    FinishPlan(bool),
    Tick,
    LocateNow,
    CueFrame(Instant),
    Week(i32),
    View(timetable::Viewport),
    Select(usize, timetable::CardPart),
    Slot(i64, bool),
    Copy,
    Paste,
    AddHere,
    CapturedEscape,
    Key(keyboard::Key, keyboard::Modifiers),
    Edit(text_editor::Action),

    Panel(Panel),
    Cancel,
    Save,
    Name(String),
    LibraryQuery(String),
    SettingsTab(editor::settings::Tab),
    ShowArchived(bool),
    Choose(String),
    ConfirmChoice,
    HighlightChoice(usize),
    UseTitle,
    CreateActivity,
    Remember(bool),
    Description(text_editor::Action),
    Link(url::Url),
    TrayLink(url::Url),
    Start(String),
    End(String),
    BeginGesture,
    AbortGesture,
    EndRuler(timetable::Viewport),
    Segment(i64, Box<Message>),
    Drag(Option<timetable::DropPlan>),
    DragWeek(i64),
    Drop(timetable::DropPlan),
    Group(Vec<usize>),
    At(iced::Rectangle, Box<Message>),
    Context(usize),
    Saved(Change, Result<Arc<Workspace>, String>),
    History(bool),
    Delete,
    Duplicate,
    Preference(Preference),
    Folder,
    File(files::FileAction),
    FileDone(Result<files::Outcome, String>),
    Ignore,
}
impl std::fmt::Debug for Message {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::mem::discriminant(self).fmt(f)
    }
}
fn boot() -> (App, Task<Message>) {
    let (session, activation) = Session::open().unwrap_or_else(|error| {
        platform::host::startup_error(&error.to_string());
        std::process::exit(1)
    });
    start(session, activation)
}
fn start(session: Session, activation: Task<Message>) -> (App, Task<Message>) {
    let (runtime, worker) = runtime::Runtime::start(&session);
    let week = session.current_week()
        + if std::env::args().any(|a| a == "--dense") {
            WEEK
        } else {
            0
        };
    let mut grid = Grid::new(&session.data.schedule, week, now(), snap(&session.data));
    grid.configure(&session.data, session.current_week());
    if let Some(view) = session.load_view() {
        grid.restore_view(view);
    }
    let error = session
        .store
        .lock()
        .unwrap_or_else(|e| panic!("workspace store lock poisoned: {e}"))
        .is_recovering()
        .then(|| "Couldn’t open the timetable. Changes can’t be saved.".into());
    let (startup, startup_blocked) = if platform::host::installed() {
        match platform::host::registration(None) {
            Ok(reg) => (reg.enabled, reg.blocked_by_windows),
            Err(_) => (false, false),
        }
    } else {
        (false, false)
    };
    (
        App {
            session,
            gesture: None,
            select_after_save: vec![],
            grid,
            error,
            archive: None,
            main: None,
            popup: None,
            tray: None,
            editor: None,
            library_query: String::new(),
            settings_tab: Default::default(),
            show_archived: false,
            last: None,
            clipboard: vec![],
            light: platform::apps_use_light_theme(),
            handle: 0,
            popup_handle: 0,
            integrated: false,
            planning: false,
            copy_hover: false,
            copy_focus: false,
            shift: false,
            sounds: vec![],
            import: None,
            startup,
            startup_blocked,
            muted: false,
            mute_until: None,
            popup_anchor: (Point::ORIGIN, false),
            popup_height: 0.,
            overflow: None,
            tray_focus: None,
            mute_menu: false,
            mute_hover: None,
            runtime,
            closing: None,
        },
        Task::batch([activation, worker, Task::done(Message::Init)]),
    )
}
