pub mod color;
pub mod datetime;
pub mod picker;
pub mod planning;
mod popup;
pub mod settings;
pub mod transfer;
use super::{timetable::clock, view::action, App, Message, COLORS};

use dawkly_core::{
    calendar::{edit_clock_range, planned_time_with_options},
    workspace::{
        recurrence::{RepeatSettings, Unit},
        Activity, Alerts, Block,
    },
};
use iced::widget::{checkbox, column, text_input};
use iced::{
    widget::{button, container, row, space, text, text_editor},
    Alignment, Color, Element, Length,
};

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
    fn description_input(&self, placeholder: &'static str) -> Element<'_, Message> {
        let inline = self.panel == Panel::MenuDescription;
        // Let the live draft wrap up to the same line limit as the menu preview.
        crate::text_menu::editor(
            &self.description,
            text_editor(&self.description)
                .id("description")
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .height(if inline {
                    Length::Shrink
                } else {
                    Length::Fixed(90.)
                })
                .max_height(if inline {
                    MENU_HEIGHT + 2. * f32::from(MENU_PAD[0])
                } else {
                    90.
                })
                .size(if inline { 13 } else { 14 })
                .line_height(if inline {
                    MENU_LINE
                } else {
                    iced::widget::text::LineHeight::Absolute(iced::Pixels(20.))
                })
                .padding(if inline { MENU_PAD } else { [5, 5] })
                .style(|theme, status| {
                    let c = crate::style::palette(theme);
                    text_editor::Style {
                        background: c.quiet_surface.into(),
                        border: crate::style::field_border(
                            c,
                            matches!(status, text_editor::Status::Focused { .. }),
                        ),
                        value: c.text,
                        placeholder: c.quiet,
                        ..text_editor::default(theme, status)
                    }
                })
                .placeholder(placeholder)
                .on_action(Message::Description)
                .key_binding(move |k| {
                    if self.panel == Panel::MenuDescription
                        && !k.modifiers.shift()
                        && k.key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                    {
                        return Some(text_editor::Binding::Custom(Message::Panel(Panel::Menu)));
                    }
                    if k.modifiers.control()
                        && k.key == iced::keyboard::Key::Named(iced::keyboard::key::Named::Enter)
                    {
                        return None;
                    }
                    text_editor::Binding::from_key_press(k)
                }),
        )
    }
    pub fn interval(&self) -> Option<(i64, i64)> {
        edit_clock_range(self.range, &self.start, &self.end)
    }
}

use crate::files::FileAction;
use settings::{hidden, ACTIONS};
pub fn reaction_label<'a>(value: &str, size: u32) -> iced::widget::Text<'a> {
    text(value.to_owned())
        .size(size)
        .shaping(iced::widget::text::Shaping::Advanced)
        .font(emoji_font(value))
}
pub fn emoji_font(value: &str) -> iced::Font {
    let flags = value.starts_with('\u{1f3f4}') && value.chars().count() > 1
        || value
            .chars()
            .next()
            .is_some_and(|ch| ('\u{1f1e6}'..='\u{1f1ff}').contains(&ch));
    iced::Font::with_name(if flags {
        "Twemoji Mozilla"
    } else {
        "Segoe UI Emoji"
    })
}

const ANALYZE_WIDTH: u32 = 446;
const REPEAT_WIDTH: u32 = 328;
fn panel_x(anchor: iced::Rectangle, width: f32, view: iced::Rectangle) -> f32 {
    let right = view.x + view.width - width - 8.;
    let x = if anchor.width > 0. && anchor.x + anchor.width + 6. > right {
        anchor.x - width - 6.
    } else {
        anchor.x + anchor.width + 4.
    };
    x.min(right).max(view.x + 8.)
}
const MENU_LINE_HEIGHT: f32 = 19.;
const MENU_HEIGHT: f32 = 5. * MENU_LINE_HEIGHT;
const MENU_LINE: iced::widget::text::LineHeight =
    iced::widget::text::LineHeight::Absolute(iced::Pixels(MENU_LINE_HEIGHT));
const MENU_PAD: [u16; 2] = [6, 8];
pub(crate) fn plain_text<'a>(
    value: impl iced::widget::text::IntoFragment<'a>,
    size: u32,
    line: iced::widget::text::LineHeight,
) -> iced::widget::Text<'a> {
    text(value)
        .size(size)
        .line_height(line)
        .shaping(iced::widget::text::Shaping::Advanced)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
}

pub(crate) fn link_placeholder(url: &url::Url) -> &'static str {
    if url.scheme() == "file" {
        "<file>...<file>"
    } else {
        "<web>...<web>"
    }
}

pub(crate) fn format_description_links(
    desc: &str,
    compact: bool,
) -> (String, Vec<(std::ops::Range<usize>, url::Url, &str)>) {
    if !compact {
        let links = crate::platform::links::ranges(desc)
            .map(|(r, url)| (r.clone(), url, &desc[r]))
            .collect();
        return (desc.to_owned(), links);
    }
    let mut out = String::new();
    let mut links = Vec::new();
    let mut cursor = 0;
    for (range, url) in crate::platform::links::ranges(desc) {
        out.push_str(&desc[cursor..range.start]);
        let start = out.len();
        out.push_str(link_placeholder(&url));
        links.push((start..out.len(), url, &desc[range.clone()]));
        cursor = range.end;
    }
    out.push_str(&desc[cursor..]);
    (out, links)
}

pub(crate) fn compact_link_text(desc: &str) -> String {
    format_description_links(desc, true).0
}

pub(crate) fn linked_text<'a>(
    desc: &'a str,
    focus: Option<usize>,
    accent: Color,
    size: u32,
    line: iced::widget::text::LineHeight,
    compact_links: bool,
) -> Option<Element<'a, Message>> {
    use iced::widget::{rich_text, span};
    let links: Vec<_> = crate::platform::links::ranges(desc).enumerate().collect();
    if links.is_empty() {
        return None;
    }
    if !compact_links {
        let mut spans = Vec::new();
        let mut cursor = 0;
        for (i, (range, url)) in links {
            if range.start > cursor {
                spans.push(span(&desc[cursor..range.start]));
            }
            cursor = range.end;
            spans.push(
                span(&desc[range])
                    .link(url)
                    .underline(true)
                    .color(accent)
                    .background_maybe((focus == Some(i)).then_some(accent.scale_alpha(0.22))),
            );
        }
        if cursor < desc.len() {
            spans.push(span(&desc[cursor..]));
        }
        return Some(
            rich_text(spans)
                .size(size)
                .line_height(line)
                .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                .on_link_click(Message::Link)
                .into(),
        );
    }
    let mut rows: Vec<Element<'a, Message>> = Vec::new();
    let mut line_start = 0;
    let mut link_pos = 0;
    for raw_line in desc.split('\n') {
        let line_end = line_start + raw_line.len();
        let mut row_items: Vec<Element<'a, Message>> = Vec::new();
        let mut cursor = line_start;
        let push_plain = |piece: &'a str, out: &mut Vec<Element<'a, Message>>| {
            for token in piece.split_inclusive(char::is_whitespace) {
                out.push(
                    text(token)
                        .size(size)
                        .line_height(line)
                        .shaping(iced::widget::text::Shaping::Advanced)
                        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
                        .into(),
                );
            }
        };
        let mut had_link = false;
        while link_pos < links.len() && links[link_pos].1 .0.start < line_end {
            let (i, (ref range, ref url)) = links[link_pos];
            if range.end <= line_start {
                link_pos += 1;
                continue;
            }
            had_link = true;
            if range.start > cursor {
                push_plain(&desc[cursor..range.start], &mut row_items);
            }
            let placeholder = link_placeholder(url);
            let target_text = &desc[range.clone()];
            let link_el = rich_text([span(placeholder)
                .link(url.clone())
                .underline(true)
                .color(accent)
                .background_maybe((focus == Some(i)).then_some(accent.scale_alpha(0.22)))])
            .size(size)
            .line_height(line)
            .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
            .on_link_click(Message::Link);
            row_items.push(
                iced::widget::tooltip(
                    link_el,
                    container(text(target_text).size(12)).padding([3, 6]),
                    iced::widget::tooltip::Position::Bottom,
                )
                .delay(std::time::Duration::from_millis(200))
                .gap(4)
                .padding(0)
                .snap_within_viewport(true)
                .style(crate::style::panel)
                .into(),
            );
            cursor = range.end;
            link_pos += 1;
        }
        if !had_link {
            rows.push(plain_text(if raw_line.is_empty() { " " } else { raw_line }, size, line).into());
        } else {
            if cursor < line_end {
                push_plain(&desc[cursor..line_end], &mut row_items);
            }
            rows.push(iced::widget::Row::with_children(row_items).wrap().into());
        }
        line_start = line_end + 1;
    }
    Some(iced::widget::Column::with_children(rows).into())
}
fn menu_preview(desc: &str) -> String {
    use iced_core::text::{Paragraph as _, Shaping, Text, Wrapping};
    use iced_graphics::text::Paragraph;
    use unicode_segmentation::UnicodeSegmentation;
    // Menu width less panel, scroll content and label padding.
    let fits = |content: &str| {
        Paragraph::with_text(Text {
            content,
            bounds: iced::Size::new(268. - 2. * (12. + 8. + 8.), f32::INFINITY),
            size: iced::Pixels(13.),
            font: iced::Font::with_name("Segoe UI"),
            line_height: MENU_LINE,
            align_x: Default::default(),
            align_y: iced::alignment::Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::WordOrGlyph,
        })
        .min_bounds()
        .height
            <= MENU_HEIGHT
    };
    if fits(desc) {
        return desc.to_owned();
    }
    let cuts: Vec<_> = desc.grapheme_indices(true).map(|(i, _)| i).collect();
    let n = cuts.partition_point(|&i| fits(&format!("{}…", &desc[..i])));
    format!("{}…", &desc[..cuts[n.saturating_sub(1)]])
}
#[test]
fn menu_preview_wraps_and_truncates_long_links() {
    let url = "https://music.youtube.com/watch?v=mztgYBzG4Ms&list=RDAMVMo7fgFa";
    assert_eq!(menu_preview(url), url);
    let long = format!("{url}{}", "abcdef".repeat(60));
    let clipped = menu_preview(&long);
    assert!(clipped.ends_with('…') && clipped.len() < long.len());
}

impl App {
    pub fn first_link(&self) -> Option<url::Url> {
        let b = self.grid.first_selected()?;
        crate::platform::links::first(b)
    }
    fn block_command(&self, key: &str) -> Option<Message> {
        let single = self.grid.selected.len() == 1;
        if !single && !matches!(key, "duplicate" | "transfer" | "delete") {
            return None;
        }
        Some(match key {
            "details" => Message::Panel(Panel::Details),
            "time" => Message::Panel(Panel::Time),
            "color" => Message::Panel(Panel::Color),
            "notifications" => Message::Panel(Panel::Alerts),
            "duplicate" => Message::Duplicate,
            "link" => Message::Link(self.first_link()?),
            "repeat" => {
                if self.grid.first_selected().is_some_and(|b| b.standalone()) {
                    return None;
                }
                Message::Panel(Panel::Repeat)
            }
            "transfer" => Message::Panel(Panel::Transfer),
            "delete" => Message::Delete,
            "reactions" => return None,
            _ => unreachable!(),
        })
    }
    pub fn block_shortcut(&self, shortcut: &str) -> Option<Message> {
        let (key, _, _) = ACTIONS
            .iter()
            .find(|(_, _, hint)| hint.eq_ignore_ascii_case(shortcut))?;
        self.block_command(key)
    }
    fn menu_description(&self, panel: Panel) -> Option<&str> {
        if panel != Panel::Menu
            || self.grid.selected.len() != 1
            || self.session.data.preferences["descriptionDisplay"] != "menu"
        {
            return None;
        }
        self.grid
            .first_selected()?
            .profile
            .description
            .as_deref()
            .filter(|s| !s.is_empty())
    }
    fn menu_urls(&self, panel: Panel) -> impl Iterator<Item = url::Url> + '_ {
        self.menu_description(panel)
            .into_iter()
            .flat_map(crate::platform::links::links)
    }
    pub fn menu_targets(&self, panel: Panel) -> Vec<(&'static str, &'static str, Message)> {
        self.menu_urls(panel)
            .map(|url| ("Description link", "", Message::Link(url)))
            .chain(self.commands(panel))
            .collect()
    }
    fn menu_buttons<'a>(
        &'a self,
        e: &Editor,
        panel: Panel,
    ) -> impl Iterator<Item = Element<'a, Message>> {
        let expanded = e.panel == Panel::More;
        let focus = e
            .menu_focus
            .filter(|_| e.panel == panel)
            .and_then(|i| i.checked_sub(self.menu_urls(panel).count()));
        self.commands(panel)
            .into_iter()
            .enumerate()
            .map(move |(i, (label, hint, msg))| {
                let trigger = matches!(msg, Message::Panel(Panel::More));
                let item = match msg {
                    Message::History(redo) => self.history_button(redo, false).width(Length::Fill),
                    _ if matches!(panel, Panel::Edit | Panel::Slot) => menu_item(label, msg),
                    _ => command(label, hint, msg),
                };
                let item = if focus == Some(i) || trigger && expanded {
                    item.style(crate::style::selected)
                } else {
                    item
                };
                if trigger {
                    iced::widget::mouse_area(item)
                        .on_enter(Message::MoreHover(MoreTarget::Trigger, true))
                        .on_exit(Message::MoreHover(MoreTarget::Trigger, false))
                        .into()
                } else {
                    item.into()
                }
            })
    }
    pub fn commands(&self, panel: Panel) -> Vec<(&'static str, &'static str, Message)> {
        if panel == Panel::Edit {
            return vec![
                ("Undo", "", Message::History(false)),
                ("Redo", "", Message::History(true)),
                (
                    if self.planning {
                        "Finish planning"
                    } else {
                        "Plan this week"
                    },
                    "",
                    Message::Planning,
                ),
                ("Analyze", "", Message::Panel(Panel::Suggestions)),
                ("Import range", "", Message::File(FileAction::Import)),
                ("Export range", "", Message::Panel(Panel::Export)),
            ];
        }
        let mut items = Vec::new();
        if panel == Panel::Slot {
            items.push(("Add block here", "", Message::AddHere));
            if !self.clipboard.is_empty() {
                items.push(("Paste block here", "", Message::Paste));
            }
            return items;
        }
        let data = &self.session.data;
        let single = self.grid.selected.len() == 1;
        let more = panel == Panel::More;
        let mut has_more = false;
        for (key, mut label, hint) in ACTIONS {
            let Some(msg) = self.block_command(key) else {
                continue;
            };
            if key == "repeat"
                && self
                    .grid
                    .first_selected()
                    .is_some_and(|b| b.profile.series_id.is_some())
            {
                label = "Edit repeat…";
            }
            if key == "delete" && !single {
                label = "Delete selected";
            }
            if hidden(&data.preferences, key) != more {
                has_more = true;
                continue;
            }
            items.push((label, hint, msg));
        }
        let reactions_hidden = hidden(&data.preferences, "reactions");
        if !more && (has_more || single && reactions_hidden) {
            items.push(("More actions", "›", Message::Panel(Panel::More)));
        }
        items
    }
    pub fn panel<'a>(&'a self, e: &'a Editor) -> Element<'a, Message> {
        let first = self.grid.first_selected();
        let data = &self.session.data;
        let schedule = &data.schedule;
        let mut body = column![].spacing(6);
        let mut footer = None;
        let title = match e.panel {
            Panel::Edit => {
                body = body.spacing(0);
                body = body.extend(self.menu_buttons(e, e.panel));
                "Edit"
            }
            Panel::Help => {
                let shortcuts = [
                    ("Tab / Shift+Tab", "Next / previous block"),
                    ("Home / End", "First / last block"),
                    ("Ctrl+← / →", "Change week"),
                    ("Ctrl+Home", "Current week"),
                    ("Arrows", "Navigate blocks"),
                    ("Enter", "Edit focused block"),
                    ("Shift+F10", "Block or slot actions"),
                    ("Alt+E", "Edit menu"),
                    ("Alt+1–8", "Color presets"),
                    ("Alt+B / S / E", "Notifications before / start / end"),
                    ("Alt+A / R", "Apply this week / remember default"),
                    ("Alt+M / C / D", "Move / copy / destination date"),
                    ("Alt+D / W", "Repeat daily / weekly"),
                    ("Alt+1–7", "Repeat weekdays in display order"),
                    ("Alt+U / N", "Repeat until / no end"),
                    ("Alt+F / T / N", "Export from / through / notes"),
                    ("Enter / Space", "Create at an empty slot"),
                    ("Delete", "Delete selection"),
                    ("Esc", "Dismiss or cancel"),
                    ("F2", "Edit time"),
                    ("Ctrl+Shift+M", "Move or copy"),
                    ("Ctrl+Shift+P", "Planned time"),
                    ("Ctrl+Up / Down", "Move focus only"),
                    ("Ctrl+Space", "Toggle selection"),
                    ("Alt+PgUp / PgDn", "Change week"),
                    ("Alt+Home", "Today"),
                    ("Ctrl+/", "Keyboard shortcuts"),
                    ("Ctrl+,", "Settings"),
                    ("Ctrl+D", "Duplicate"),
                    ("Ctrl+C / V", "Copy / paste at selected time"),
                    ("Ctrl+Z", "Undo"),
                    ("Ctrl+Y / Ctrl+Shift+Z", "Redo"),
                    ("Right-drag", "Select a group"),
                    ("Ctrl-drag", "Copy"),
                    ("Alt-drag", "Push"),
                    ("Shift-drag", "One minute per step"),
                    ("Ctrl+Enter", "Save changes"),
                    ("Ctrl+N", "Edit note"),
                    ("Ctrl+Shift+A", "Analyze repeats"),
                    ("Menu / Shift+F10", "Block menu"),
                    ("Ctrl++ / Ctrl+−", "Zoom in / out"),
                    ("Ctrl+wheel", "Zoom"),
                    ("Ctrl+0", "Fit day"),
                    ("Shift+Close", "Quit"),
                    ("Ctrl+Shift+Q", "Quit"),
                    ("Tab / ↑ / ↓", "Browse activity suggestions"),
                    ("Enter", "Confirm activity choice"),
                    (
                        "Shift",
                        "Preview while pointing at Copy previous week or focusing it",
                    ),
                    ("Shift+Enter", "Quick copy when focused"),
                    ("Tray ↑ / ↓ / Tab", "Navigate actions"),
                    ("Tray → / ←", "Open / close mute options"),
                    ("Tray Enter / Space", "Activate highlighted action"),
                    ("E / T / C / N", "Block, time, color, alerts"),
                    ("R / M / D", "Repeat, move, duplicate"),
                    ("L / Ctrl+click", "Open first link"),
                    ("G / ← / →", "Choose reaction"),
                    ("Space / Enter", "Apply or remove reaction"),
                ];
                // Two columns when space permits, one scrollable list in small windows.
                let mut groups = row![].width(Length::Fill).spacing(20);
                for chunk in shortcuts.chunks(shortcuts.len().div_ceil(2)) {
                    let mut list = column![].spacing(3).width(326);
                    for &(keys, desc) in chunk {
                        list = list.push(row![
                            settings::heading(keys).size(13).width(134),
                            text(desc).size(13).width(Length::Fill)
                        ]);
                    }
                    groups = groups.push(list);
                }
                body = body.push(groups.wrap());
                "Keyboard and mouse"
            }
            Panel::Create | Panel::Details => {
                body = body.push(picker::title_field(e));
                let suggestions = schedule.suggestions(&e.name, &self.session.scores);
                let marked = picker::active(e.marked, &suggestions);
                let new_title = suggestions
                    .options
                    .iter()
                    .any(|c| matches!(c, dawkly_core::activity::Choice::Create(_)));
                if matches!(e.choice, Selection::Typing) {
                    if e.name.trim().is_empty() && !suggestions.options.is_empty() {
                        let label = if self.session.scores.is_empty() {
                            "Recently used"
                        } else {
                            "Suggested activities"
                        };
                        body = body.push(text(label).size(11).style(text::secondary));
                    }
                    body = body.push(picker::suggestions(suggestions.options, marked));
                } else if new_title && matches!(e.choice, Selection::Create) {
                    body = body.push(picker::create_activity(&e.name, false));
                }
                if e.panel == Panel::Create {
                    "Add block"
                } else {
                    body = body.push(e.description_input("Add a description"));
                    if matches!(
                        &e.choice,
                        Selection::Saved(_) | Selection::Restore(_) | Selection::NewActivity
                    ) {
                        body = body.push(
                            checkbox(e.remember)
                                .size(14)
                                .text_size(13)
                                .label("Save description as default")
                                .on_toggle(Message::Remember),
                        );
                    }
                    footer = Some(save_actions());
                    "Edit block"
                }
            }
            Panel::Note => unreachable!("Notes are edited on the timetable"),
            Panel::Time => {
                body = body.push(planning::time_fields(e));
                if first.is_some_and(|b| !b.standalone()) {
                    body = body.push(
                        checkbox(e.remember)
                            .size(14)
                            .text_size(13)
                            .label("Save duration as default")
                            .on_toggle(Message::Remember),
                    );
                }
                footer = Some(save_actions());
                "Edit time"
            }
            Panel::Transfer => {
                if let Some(draft) = &e.transfer {
                    body = draft.controls(!self.grid.ghosts.is_empty());
                }
                "Move or copy"
            }
            Panel::Slot => {
                body = body.extend(self.menu_buttons(e, e.panel));
                "Time slot"
            }
            Panel::Menu | Panel::MenuDescription | Panel::More => {
                let single = self.grid.selected.len() == 1;

                body = column![];
                if single && data.preferences["descriptionDisplay"] == "menu" {
                    if e.panel == Panel::MenuDescription {
                        body = body.push(e.description_input("Description"));
                    } else if let Some(desc) = self.menu_description(Panel::Menu) {
                        // The outer menu scrolls. Never cut off a URL or hide later links.
                        let content = linked_text(
                            desc,
                            e.menu_focus.filter(|_| e.panel == Panel::Menu),
                            crate::style::colors(self.dark()).accent,
                            13,
                            MENU_LINE,
                            self.grid.compact_links,
                        )
                        .unwrap_or_else(|| {
                            plain_text(
                                e.preview.get_or_init(|| menu_preview(desc)).as_str(),
                                13,
                                MENU_LINE,
                            )
                            .into()
                        });
                        let display = container(content)
                            .padding(MENU_PAD)
                            .width(Length::Fill)
                            .clip(true);
                        body = body.push(
                            iced::widget::mouse_area(display)
                                .on_double_click(Message::Panel(Panel::MenuDescription)),
                        );
                    }
                }
                body = body.extend(self.menu_buttons(e, Panel::Menu));
                if single && !hidden(&data.preferences, "reactions") {
                    body = body.push(iced::widget::rule::horizontal(1)).push(
                        self.quick_reactions(first, e.marked.filter(|_| e.panel != Panel::More)),
                    );
                }
                "Block actions"
            }
            Panel::Color | Panel::Alerts => {
                let color = e.panel == Panel::Color;
                if color {
                    body = body.push(color::palette(e));
                } else {
                    body = body.push(self.alert_options(e));
                }
                if first.is_some_and(|b| !b.standalone()) {
                    body = body
                        .push(
                            checkbox(e.across)
                                .size(14)
                                .text_size(13)
                                .label("Same activity this week")
                                .on_toggle(|v| Message::Field(Field::Across(v))),
                        )
                        .push(
                            checkbox(e.remember)
                                .size(14)
                                .text_size(13)
                                .label("Save as activity default")
                                .on_toggle(Message::Remember),
                        );
                }
                footer = Some(save_actions());
                if color {
                    "Color"
                } else {
                    "Notifications"
                }
            }
            Panel::Emoji => {
                body = self.emoji_panel(e, first);
                "Emoji"
            }
            Panel::Repeat
            | Panel::Suggestions
            | Panel::Import
            | Panel::Export
            | Panel::CopyWeek => {
                let (t, c) = self.planning_panel(e, &mut footer);
                body = c;
                t
            }
            Panel::Stats => {
                let deduplicate = data.preferences["deduplicatePlannedTime"]
                    .as_bool()
                    .unwrap_or(false);
                let (totals, total) =
                    planned_time_with_options(&self.grid.blocks, self.grid.week, deduplicate);
                let max = (totals.values().max().copied().unwrap_or(0).max(480) as f32 / 240.)
                    .ceil()
                    * 240.;
                let mut seen = std::collections::HashSet::new();
                let mut rows: Vec<_> = self
                    .grid
                    .blocks
                    .iter()
                    .filter(|b| seen.insert(b.group_id()))
                    .filter_map(|b| Some((b, *totals.get(b.group_id())?)))
                    .collect();
                rows.sort_by_key(|(b, _)| (self.grid.name(b), b.group_id()));
                for (a, m) in rows {
                    let color = a.color.parse::<Color>().unwrap_or(Color::WHITE);
                    body = body.push(
                        row![
                            text(self.grid.name(a))
                                .size(13)
                                .width(Length::FillPortion(4)),
                            iced::widget::progress_bar(0.0..=max, m as f32)
                                .length(Length::FillPortion(4))
                                .girth(6)
                                .style(move |theme: &iced::Theme| {
                                    iced::widget::progress_bar::Style {
                                        background: crate::style::palette(theme).grid.into(),
                                        bar: color.into(),
                                        border: iced::border::rounded(5),
                                    }
                                }),
                            text(duration(m))
                                .size(13)
                                .width(80)
                                .align_x(iced::alignment::Horizontal::Right)
                        ]
                        .align_y(Alignment::Center)
                        .spacing(8),
                    );
                }
                if total == 0 {
                    body = body.push(text("No activities scheduled this week"));
                } else {
                    body = body.push(row![
                        space().width(Length::Fill),
                        text(format!("Total  {}", duration(total))).size(13)
                    ]);
                }
                "Planned time"
            }
            Panel::Settings => unreachable!("settings uses the main window"),
            Panel::Remove => {
                if let Some(a) = &e.activity {
                    body=body.push(text(format!("Remove {} from saved activities? Existing blocks will stay in your timetable.",a.name)).size(14))
                     .push(row![dialog_button("Cancel").on_press(Message::Cancel),dialog_button("Remove").style(crate::style::primary).on_press(Message::Library(a.id.clone(),true))]);
                }
                "Remove activity"
            }
            Panel::Activity => {
                body = self.activity_editor(e);
                footer = Some(save_actions());
                "Saved activity"
            }
            Panel::Reset => {
                body = body
                    .push(text(
                        "Your timetable and saved activities will stay in place.",
                    ))
                    .push(
                        dialog_button("Reset preferences")
                            .style(crate::style::primary)
                            .on_press(Message::Save),
                    );
                "Reset preferences?"
            }
            Panel::Restore => {
                if let Some((info, _)) = &self.archive {
                    body = body.push(text(info)).push(
                        dialog_button("Replace timetable")
                            .style(crate::style::primary)
                            .on_press(Message::Save),
                    );
                }
                "Restore backup"
            }
        };
        let mut panel = if matches!(
            e.panel,
            Panel::Menu
                | Panel::More
                | Panel::MenuDescription
                | Panel::Slot
                | Panel::Edit
                | Panel::Emoji
        ) {
            column![]
        } else {
            column![row![
                settings::heading(title).size(match e.panel {
                    Panel::Create => 12,
                    Panel::Stats => 14,
                    _ => 15,
                }),
                space().width(Length::Fill),
                crate::view::hint(crate::view::glyph('\u{E711}', Message::Cancel), "Close")
            ]
            .align_y(Alignment::Center)]
        }
        .spacing(7);
        if let Some(error) = &self.error {
            panel = panel.push(text(error).size(13).color(Color::from_rgb8(210, 100, 90)));
        }
        let compact = matches!(
            e.panel,
            Panel::Menu
                | Panel::MenuDescription
                | Panel::More
                | Panel::Create
                | Panel::Slot
                | Panel::Edit
                | Panel::Emoji
        );
        let fields = crate::style::scroll(body.padding([0, if compact { 1 } else { 4 }]));
        // The fields determine the natural height. Reserve the action row before
        // constraining the scroll viewport, even when the window is very short.
        let panel = if let Some(actions) = footer {
            panel.push(iced::widget::stack![
                container(fields).padding(iced::Padding::default().bottom(ACTION_HEIGHT + 12.)),
                container(actions)
                    .padding([0, 4])
                    .align_bottom(Length::Fill),
            ])
        } else {
            panel.push(fields)
        };
        let pane = container(panel)
            .width(if matches!(e.panel, Panel::Edit | Panel::Slot) {
                230
            } else if e.panel == Panel::Suggestions {
                ANALYZE_WIDTH
            } else if e.analysis.is_some() {
                REPEAT_WIDTH
            } else if e.panel == Panel::Help {
                752
            } else if e.panel == Panel::Stats {
                344
            } else if e.panel == Panel::Emoji {
                296
            } else if matches!(
                e.panel,
                Panel::Menu | Panel::MenuDescription | Panel::Create | Panel::More
            ) {
                268
            } else {
                390
            })
            .padding(if compact { 7 } else { 14 })
            .style(crate::style::popup);
        let pane =
            iced::widget::mouse_area(crate::style::shadowed(pane, crate::style::POPUP_RADIUS))
                .on_press(Message::Ignore)
                .on_right_press(Message::Ignore);
        if let Some(anchor) = e.anchor {
            if matches!(e.panel, Panel::Menu | Panel::More) {
                return popup::anchored(
                    iced::widget::sensor(pane)
                        .on_show(Message::MenuSize)
                        .on_resize(Message::MenuSize),
                    anchor,
                );
            }
            return popup::anchored(pane, anchor);
        }
        let outer = container(pane)
            .padding(iced::Padding {
                top: 42.,
                left: 12.,
                right: 12.,
                bottom: 12.,
            })
            .width(Length::Fill)
            .height(Length::Fill);
        match e.panel {
            Panel::CopyWeek => outer.padding(12).center(Length::Fill).into(),
            Panel::Repeat if e.analysis.is_some() => {
                // Pin to the centered panel with an 8 unit gap, stopping at the window inset.
                container(
                    outer
                        .max_width(ANALYZE_WIDTH + 2 * (REPEAT_WIDTH + 8 + 12))
                        .align_right(Length::Fill)
                        .center_y(Length::Fill),
                )
                .center_x(Length::Fill)
                .into()
            }
            Panel::Transfer | Panel::Repeat | Panel::Import => outer
                .align_right(Length::Fill)
                .align_top(Length::Fill)
                .into(),
            Panel::Help => outer.center_x(Length::Fill).into(),
            Panel::Edit => outer
                .padding(iced::Padding {
                    left: 156.,
                    top: 38.,
                    right: 8.,
                    bottom: 8.,
                })
                .into(),
            Panel::Stats => outer
                .padding(iced::Padding {
                    top: 42.,
                    right: if self.integrated { 204. } else { 60. },
                    ..Default::default()
                })
                .align_right(Length::Fill)
                .into(),
            _ => outer.center(Length::Fill).into(),
        }
    }
}
const ACTION_HEIGHT: f32 = 35.;
fn dialog_button(label: &str) -> iced::widget::Button<'_, Message> {
    button(container(settings::heading(label).size(13)).center_y(ACTION_HEIGHT))
        .padding([0, 13])
        .style(crate::style::secondary)
}
fn save_actions<'a>() -> iced::widget::Row<'a, Message> {
    row![
        space().width(Length::Fill),
        dialog_button("Cancel").on_press(Message::Cancel),
        dialog_button("Save")
            .style(crate::style::primary)
            .on_press(Message::Save)
    ]
    .spacing(8)
}
fn command<'a>(label: &'a str, hint: &'a str, msg: Message) -> iced::widget::Button<'a, Message> {
    let danger = matches!(msg, Message::Delete);
    button(
        row![
            text(label).size(13),
            space().width(Length::Fill),
            text(hint).size(12)
        ]
        .align_y(Alignment::Center),
    )
    .style(move |theme, status| {
        let mut style = crate::view::action_style(theme, status);
        if danger {
            style.text_color = crate::style::palette(theme).danger;
        }
        style
    })
    .padding([9, 9])
    .height(35)
    .on_press(msg)
}
fn menu_item(label: &str, message: Message) -> iced::widget::Button<'_, Message> {
    button(text(label).size(13))
        .width(Length::Fill)
        .height(35)
        .padding(9)
        .style(crate::view::action_style)
        .on_press(message)
}
pub(crate) fn duration(m: i64) -> String {
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h}h"),
        (h, m) => format!("{h}h {m} min"),
    }
}
#[test]
fn duration_units() {
    assert_eq!(duration(180), "3h");
    assert_eq!(duration(195), "3h 15 min");
    assert_eq!(duration(15), "15 min");
}
#[test]
fn description_pixels_stay_inside_the_editor() {
    use iced::{Font, Pixels, Size, Theme};
    use iced_core::renderer::Headless;
    let mut editor = Editor::new(Panel::MenuDescription, (0, 60));
    let mut renderer = iced::Renderer::new(Font::with_name("Segoe UI"), Pixels(14.));
    for (panel, height) in [(Panel::MenuDescription, 50.), (Panel::Details, 90.)] {
        editor.panel = panel;
        let numbers =
            "1234567890".repeat(5) + "Review notes, then work through the practice problems.";
        for sample in [
            "https://music.youtube.com/watch?v=mztgYBzG4Ms&list=RDAMVMo7fgFaXKVa0",
            numbers.as_str(),
        ] {
            editor.description = text_editor::Content::with_text(&sample.repeat(4));
            let root = container(editor.description_input("Description"))
                .width(228)
                .height(height);
            let mut ui = iced_runtime::UserInterface::build(
                root,
                Size::new(300., 140.),
                Default::default(),
                &mut renderer,
            );
            ui.draw(
                &mut renderer,
                &Theme::Dark,
                &Default::default(),
                iced::mouse::Cursor::Unavailable,
            );
            for scale in [1., 1.25, 1.5, 1.75, 2.] {
                let size = Size::new((300. * scale) as u32, (140. * scale) as u32);
                let pixels = renderer.screenshot(size, scale, Color::BLACK);
                assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] > 128));
                for (i, p) in pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .enumerate()
                    .filter(|(_, p)| p[0] > 128)
                {
                    let (x, y) = (i % size.width as usize, i / size.width as usize);
                    assert!(
                        x as f32 <= 228. * scale && y as f32 <= height * scale,
                        "{panel:?} {scale} at {x},{y} {p:?}"
                    );
                }
            }
        }
    }
}
#[test]
fn menu_description_grows_with_the_draft_and_stops_at_five_lines() {
    use iced_core::{layout::Limits, widget::Tree};
    let renderer = iced::Renderer::new(iced::Font::with_name("Segoe UI"), iced::Pixels(14.));
    let mut editor = Editor::new(Panel::MenuDescription, (0, 60));
    for lines in [1, 3, 5, 8, 2] {
        editor.description = text_editor::Content::with_text(&vec!["Line"; lines].join("\n"));
        let mut input = editor.description_input("Description");
        let mut tree = Tree::new(&input);
        let bounds = input.as_widget_mut().layout(
            &mut tree,
            &renderer,
            &Limits::new(iced::Size::ZERO, iced::Size::new(252., f32::INFINITY)),
        );
        assert_eq!(
            bounds.size().height,
            12. + lines.min(5) as f32 * MENU_LINE_HEIGHT,
            "{lines} lines"
        );
    }
}
