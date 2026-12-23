pub mod color;
pub mod datetime;
mod dialogs;
mod forms;
mod menu;
pub mod picker;
pub mod planning;
mod popup;
pub mod settings;
pub mod transfer;

use super::{timetable::clock, view::action, App, Message, COLORS};
use dawkly_core::{
    calendar::edit_clock_range,
    workspace::{
        recurrence::{RepeatSettings, Unit},
        Activity, Alerts, Block,
    },
};
use iced::widget::{button, checkbox, container, row, space, text, text_editor, text_input};
use iced::{Alignment, Color, Element, Length};

pub(crate) use forms::{dialog_button, duration, panel_x, save_actions};
pub use forms::{emoji_font, reaction_label};
pub(crate) use menu::{compact_link_text, format_description_links, linked_text, plain_text};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Panel {
    Edit,
    Help,
    Menu,
    MenuDescription,
    Slot,
    Transfer,
    More,
    Import,
    Export,
    Suggestions,
    Remove,
    Activity,
    Emoji,
    Reset,
    Create,
    Details,
    Note,
    Time,
    Color,
    Alerts,
    Repeat,
    Stats,
    Settings,
    CopyWeek,
    Restore,
}

pub enum Selection {
    Typing,
    Saved(String),
    Restore(String),
    Create,
    NewActivity,
}

#[derive(Clone)]
pub enum Field {
    Interval(String),
    RepeatDays(String),
    Until(String),
    Unit(Unit),
    Day(i64),
    Color(String),
    Hex(String),
    Hsv([f32; 3], String),
    CustomColor,
    Across(bool),
    Alert(&'static str, dawkly_core::workspace::AlertMode),
    Sound(String),
    Duration(String),
    ToggleIcons,
    Icon(String),
    IconQuery(String),
    CopyDay(usize),
    CopyActivity(String),
    EmojiCategory(usize),
    EmojiPage(i32),
    PlanningTime(String),
    Slider(&'static str, u16),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoreTarget {
    Trigger,
    Submenu,
}

pub struct Editor {
    pub more_target: Option<MoreTarget>,
    pub transfer: Option<transfer::Draft>,
    pub slider: Option<(&'static str, u16)>,
    pub marked: Option<usize>,
    pub more_delay: Option<std::time::Instant>,
    pub menu_size: iced::Size,
    pub menu_focus: Option<usize>,
    pub across: bool,
    pub activity: Option<Activity>,
    pub alerts: Alerts,
    pub color: String,
    pub hsv: Option<[f32; 3]>,
    pub icon: Option<String>,
    pub icons_open: bool,
    pub reactions_open: bool,
    pub icon_query: String,
    pub duration: String,
    pub repeat: Option<RepeatSettings>,
    pub repeat_source: Option<Block>,
    pub analysis: Option<Box<Editor>>,
    pub every: String,
    pub repeat_days: String,
    pub until: String,
    pub days: [bool; 7],
    pub excluded: Vec<String>,
    pub skipped: usize,
    pub anchor: Option<iced::Rectangle>,
    pub original_week: Option<i64>,
    pub emoji_category: usize,
    pub emoji_page: usize,
    pub from_settings: bool,
    pub close_on_save: bool,
    pub sound_rename: Option<(String, String)>,
    pub planning_time: String,
    pub panel: Panel,
    pub picker: Option<datetime::Picker>,
    pub picker_anchor: iced::Point,
    pub name: String,
    preview: std::cell::OnceCell<String>,
    pub description: text_editor::Content,
    pub written: bool,
    pub after_description: Option<Message>,
    pub remember: bool,
    pub note: text_editor::Content,
    pub start: String,
    pub end: String,
    pub range: (i64, i64),
    pub choice: Selection,
}

impl Editor {
    pub fn new(panel: Panel, range: (i64, i64)) -> Self {
        Self {
            panel,
            picker: None,
            picker_anchor: iced::Point::ORIGIN,
            transfer: None,
            slider: None,
            marked: None,
            more_target: None,
            more_delay: None,
            menu_size: iced::Size::ZERO,
            menu_focus: None,
            across: false,
            activity: None,
            alerts: Alerts::default(),
            color: COLORS[0].into(),
            hsv: None,
            icon: None,
            icons_open: false,
            reactions_open: false,
            icon_query: String::new(),
            duration: String::new(),
            repeat: None,
            repeat_source: None,
            analysis: None,
            every: "1".into(),
            repeat_days: "0".into(),
            until: String::new(),
            days: [true; 7],
            excluded: vec![],
            skipped: 0,
            anchor: None,
            original_week: None,
            emoji_category: 0,
            emoji_page: 0,
            from_settings: false,
            close_on_save: false,
            sound_rename: None,
            planning_time: String::new(),
            range,
            name: String::new(),
            preview: Default::default(),
            description: text_editor::Content::new(),
            written: false,
            after_description: None,
            remember: false,
            note: text_editor::Content::new(),
            start: clock(range.0),
            end: clock(range.1),
            choice: Selection::Typing,
        }
    }

    pub fn fill(&mut self, b: &Block, name: &str) {
        self.color = b.color.clone();
        self.alerts = b.profile.alerts.clone().unwrap_or_default();
        self.name = name.to_string();
        self.choice = if b.standalone() {
            Selection::Create
        } else {
            Selection::Saved(b.activity_id.clone())
        };
        self.description =
            text_editor::Content::with_text(b.profile.description.as_deref().unwrap_or(""));
        self.note = text_editor::Content::with_text(b.profile.note.as_deref().unwrap_or(""));
    }

    pub fn interval(&self) -> Option<(i64, i64)> {
        edit_clock_range(self.range, &self.start, &self.end)
    }
}

impl App {
    pub fn panel<'a>(&'a self, e: &'a Editor) -> Element<'a, Message> {
        let mut footer = None;
        let (title, body) = match e.panel {
            Panel::Edit
            | Panel::Help
            | Panel::Slot
            | Panel::Menu
            | Panel::MenuDescription
            | Panel::More => self.menu_panel(e),
            _ => self.dialog_panel(e, &mut footer),
        };
        self.panel_shell(e, title, body, footer)
    }
}
