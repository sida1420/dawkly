mod activities;
mod appearance;
mod reminders;
mod system;
mod timetable;

use super::*;
use iced::widget::column;
use serde_json::{json, Value};

#[derive(Clone)]
pub enum Preference {
    Set(&'static str, Value),
    Default(&'static str, &'static str, String),
    ToggleAction(&'static str),
    Reset,
}

pub const ACTIONS: [(&str, &str, &str); 10] = [
    ("details", "Edit block", "E"),
    ("time", "Edit time", "T"),
    ("color", "Edit color", "C"),
    ("notifications", "Notifications", "N"),
    ("duplicate", "Duplicate", "D"),
    ("link", "Open first link", "L"),
    ("repeat", "Repeat…", "R"),
    ("transfer", "Move or copy…", "M"),
    ("delete", "Delete block", "Delete"),
    ("reactions", "Reactions", "G"),
];

pub fn hidden(p: &Value, key: &str) -> bool {
    p["hiddenBlockActions"]
        .as_array()
        .is_some_and(|v| v.iter().any(|s| s == key))
}

fn defaults(event: &str) -> Value {
    json!({"mode":if event=="start" {"both"}else{"off"},"sound":dawkly_core::WINDOWS_DEFAULT})
}

impl Preference {
    pub fn apply(self, p: &mut Value) {
        match self {
            Self::Set(key, value) => p[key] = value,
            Self::Default(event, key, value) => {
                let profile = &mut p["reminderDefaults"][event];
                if profile.is_null() {
                    *profile = defaults(event);
                }
                profile[key] = value.into();
            }
            Self::ToggleAction(key) => {
                let mut v = p["hiddenBlockActions"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default();
                if hidden(p, key) {
                    v.retain(|s| s != key);
                } else {
                    v.push(key.into());
                }
                p["hiddenBlockActions"] = v.into();
            }
            Self::Reset => *p = json!({}),
        }
    }
}

fn set(key: &'static str, v: impl Into<Value>) -> Message {
    Message::Preference(Preference::Set(key, v.into()))
}

pub fn pick<'a>(
    label: impl Into<String>,
    on: bool,
    msg: Message,
) -> iced::widget::Button<'a, Message> {
    let b = button(text(label.into()).size(13))
        .padding([5, 8])
        .on_press(msg);
    b.style(move |t, s| crate::style::choice(t, s, on))
}

pub(super) fn highlight<'a>(content: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    iced::widget::hover(
        content,
        // Hover clips repaint damage to the row. Keep antialiased edges inside
        // that clip at fractional display scales without reducing the hit area.
        container(
            container(space())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|theme: &iced::Theme| container::Style {
                    background: Some(theme.palette().text.scale_alpha(0.06).into()),
                    border: iced::border::rounded(5),
                    ..Default::default()
                }),
        )
        .padding(1),
    )
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Appearance,
    Timetable,
    Activities,
    Reminders,
    System,
}

impl Tab {
    pub fn header(self) -> Element<'static, Message> {
        let mut tabs = row![].spacing(24);
        for (tab, label) in [
            (Self::Appearance, "Appearance"),
            (Self::Timetable, "Timetable"),
            (Self::Activities, "Activities"),
            (Self::Reminders, "Reminders"),
            (Self::System, "System"),
        ] {
            let active = tab == self;
            let title = if active {
                heading(label)
            } else {
                text(label).size(14)
            };
            tabs = tabs.push(
                button(
                    column![
                        container(title).center_y(38),
                        container(space())
                            .width(Length::Fill)
                            .height(2)
                            .style(move |t| {
                                let accent = crate::style::palette(t).accent;
                                container::Style::default().background(if active {
                                    accent
                                } else {
                                    Color::TRANSPARENT
                                })
                            })
                    ]
                    .width(Length::Shrink),
                )
                .padding(0)
                .style(move |theme, status| {
                    let mut style = button::text(theme, status);
                    let c = crate::style::palette(theme);
                    style.text_color = if active || status != button::Status::Active {
                        c.text
                    } else {
                        c.quiet
                    };
                    style
                })
                .on_press(Message::SettingsTab(tab)),
            );
        }
        column![
            row![
                crate::view::hint(
                    crate::view::glyph('\u{E72B}', Message::Cancel),
                    "Back to timetable"
                ),
                heading("Settings").size(24)
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            tabs
        ]
        .spacing(10)
        .into()
    }
}

fn section<'a>(
    title: &'static str,
    rows: iced::widget::Column<'a, Message>,
) -> Element<'a, Message> {
    column![heading(title).size(15), rows]
        .spacing(10)
        .width(Length::Fill)
        .into()
}

fn pair<'a>(
    compact: bool,
    left: impl Into<Element<'a, Message>>,
    right: impl Into<Element<'a, Message>>,
) -> iced::widget::Column<'a, Message> {
    if compact {
        return column![].push(left).push(right).spacing(24);
    }
    column![row![
        container(left).width(Length::Fill),
        container(right).width(Length::Fill)
    ]
    .spacing(36)]
}

fn segments<'a>(
    items: impl IntoIterator<Item = (&'static str, bool, Message)>,
) -> Element<'a, Message> {
    let mut bar = row![].spacing(2);
    for (name, active, msg) in items {
        bar = bar.push(
            button(text(name).size(13))
                .padding([4, 8])
                .on_press(msg)
                .style(move |t, status| {
                    let c = crate::style::palette(t);
                    let mut style = crate::view::action_style(t, status);
                    if active {
                        style.background = Some(c.text.scale_alpha(0.1).into());
                        style.border = iced::border::rounded(5);
                        style.text_color = c.text;
                    }
                    style
                }),
        );
    }
    container(bar)
        .padding(3)
        .style(|t: &iced::Theme| container::Style {
            background: Some(t.palette().text.scale_alpha(0.05).into()),
            border: iced::border::rounded(7),
            ..Default::default()
        })
        .into()
}

fn switch(value: bool) -> iced::widget::Toggler<'static, Message> {
    iced::widget::toggler(value)
        .size(17)
        .style(move |theme, status| {
            let c = crate::style::palette(theme);
            iced::widget::toggler::Style {
                background: if value {
                    c.accent
                } else {
                    c.text.scale_alpha(0.2)
                }
                .into(),
                foreground: if value { c.canvas } else { c.quiet }.into(),
                background_border_color: if value { c.accent } else { c.quiet },
                background_border_width: 0.,
                ..iced::widget::toggler::default(theme, status)
            }
        })
}

fn preference_row<'a>(
    label: &'a str,
    control: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    let help = match label {
        "Snap interval" => "Sets the step size when dragging or resizing blocks.",
        "Active range" => "Makes rows for busier hours taller and rows for quieter hours shorter.",
        "Compact links" => {
            "Display links as <web>...<web> or <file>...<file> with the full target on hover."
        }
        "Count overlapping blocks separately" => {
            "When off, overlapping blocks count only once toward Planned time."
        }
        "Custom sound volume (%)" => {
            "Applies only to imported custom WAV sounds. Windows default chimes follow system volume."
        }
        "Locate now with a mouse wiggle" => {
            "Move the pointer quickly back and forth to highlight the current time."
        }
        _ => "",
    };

    let item = highlight(
        container(
            row![text(label).size(14).width(Length::Fill), control.into()]
                .spacing(6)
                .align_y(Alignment::Center),
        )
        .padding([0, 6])
        .center_y(42),
    );
    if help.is_empty() {
        item
    } else {
        crate::view::hint(item, help)
    }
}

fn setting<'a>(label: &'a str, control: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    let row = row![text(label).size(14).width(Length::Fill), control.into()]
        .spacing(12)
        .align_y(Alignment::Center);
    highlight(column![
        container(row).padding([0, 14]).center_y(43),
        iced::widget::rule::horizontal(1).style(|t| iced::widget::rule::Style {
            color: crate::style::palette(t).grid,
            ..iced::widget::rule::default(t)
        })
    ])
}

#[derive(Clone, PartialEq)]
struct Choice<T>(String, T);
impl<T> std::fmt::Display for Choice<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

fn select<'a, T: Clone + PartialEq + 'a>(
    current: T,
    values: impl IntoIterator<Item = (String, T)>,
    change: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    select_width(132, current, values, change)
}

fn select_width<'a, T: Clone + PartialEq + 'a>(
    width: u32,
    current: T,
    values: impl IntoIterator<Item = (String, T)>,
    change: impl Fn(T) -> Message + 'a,
) -> Element<'a, Message> {
    let items: Vec<_> = values
        .into_iter()
        .map(|(name, value)| Choice(name, value))
        .collect();
    let selected = items.iter().find(|item| item.1 == current).cloned();
    use iced_core::text::Renderer as _;

    // Tiny-skia can paint centered pick-list glyphs outside the scroll viewport.
    // Lay out both glyph runs as ordinary clipped text, leaving input to the list.
    let label = selected
        .as_ref()
        .map(|item| item.0.clone())
        .unwrap_or_default();

    let list = iced::widget::pick_list(items, selected, move |item| change(item.1))
        .handle(iced::widget::pick_list::Handle::None)
        .text_size(14)
        .width(width)
        .padding([5, 9])
        .menu_style(|theme| {
            let c = crate::style::palette(theme);
            iced::widget::overlay::menu::Style {
                background: c.surface.into(),
                border: iced::border::rounded(9).width(1).color(c.line),
                text_color: c.text,
                selected_background: c.soft.into(),
                selected_text_color: c.accent_ink,
                shadow: Default::default(),
            }
        })
        .style(|theme, status| iced::widget::pick_list::Style {
            text_color: Color::TRANSPARENT,
            background: crate::style::palette(theme).quiet_surface.into(),
            border: iced::border::rounded(7),
            ..iced::widget::pick_list::default(theme, status)
        });
    iced::widget::stack![
        list,
        container(
            text(label)
                .size(14)
                .wrapping(iced::widget::text::Wrapping::None)
        )
        .padding([5, 9])
        .width(width - 20)
        .clip(true),
        container(
            text(iced::Renderer::ARROW_DOWN_ICON.to_string())
                .font(iced::Renderer::ICON_FONT)
                .size(16)
        )
        .padding([0, 9])
        .align_right(width)
        .center_y(iced::Fill)
        .clip(true)
    ]
    .into()
}

fn options(key: &'static str, current: &str, items: &[(&str, &str)]) -> Element<'static, Message> {
    select_width(
        if key == "planningAction" { 174 } else { 132 },
        current.to_owned(),
        items
            .iter()
            .map(|&(label, value)| (label.to_owned(), value.to_owned())),
        move |v| set(key, v),
    )
}

pub(crate) fn small_button(label: &str, msg: Message) -> iced::widget::Button<'_, Message> {
    button(container(text(label).size(13)).center_y(29))
        .padding([0, 10])
        .style(crate::style::secondary)
        .on_press(msg)
}

pub fn heading(s: &str) -> iced::widget::Text<'_> {
    text(s).size(14).font(iced::Font {
        weight: iced::font::Weight::Semibold,
        ..Default::default()
    })
}

fn mode_name(mode: &str) -> &'static str {
    match mode {
        "off" => "Off",
        "both" => "Notification + sound",
        "popup" => "Notification",
        "sound" => "Sound",
        _ => "Default",
    }
}

impl App {
    fn sound_name<'a>(&'a self, id: &str) -> &'a str {
        match id {
            "default" => "Default",
            "windows-default" => "Windows default",
            "silent" => "Silent",
            _ => self
                .sounds
                .iter()
                .find(|s| s.id == id)
                .map_or("Unavailable", |s| &s.name),
        }
    }

    pub fn alert_options<'a>(&'a self, e: &Editor) -> iced::widget::Column<'a, Message> {
        use dawkly_core::workspace::AlertMode::*;
        const ALERT_WIDTH: u32 = 174;
        let mut c = column![];
        for (key, label, mode) in [
            ("before", "Before", &e.alerts.before),
            ("start", "Start", &e.alerts.start),
            ("end", "End", &e.alerts.end),
        ] {
            let modes = [
                ("default", Default),
                ("both", Both),
                ("popup", Popup),
                ("sound", Sound),
                ("off", Off),
            ];
            c = c.push(setting(
                label,
                select_width(
                    ALERT_WIDTH,
                    mode.clone(),
                    modes.map(|(id, value)| (mode_name(id).into(), value)),
                    move |value| Message::Field(Field::Alert(key, value)),
                ),
            ));
        }
        let sounds = ["default", dawkly_core::WINDOWS_DEFAULT, "silent"]
            .into_iter()
            .chain(self.sounds.iter().map(|s| s.id.as_str()))
            .map(|id| (self.sound_name(id).to_owned(), id.to_owned()));
        c.push(setting(
            "Sound",
            select_width(ALERT_WIDTH, e.alerts.sound.clone(), sounds, |v| {
                Message::Field(Field::Sound(v))
            }),
        ))
    }

    pub(super) fn reminder_summary(&self, alerts: Option<&Alerts>) -> String {
        use dawkly_core::workspace::AlertMode;
        let Some(a) = alerts else {
            return "App defaults".into();
        };
        let mut parts = Vec::new();
        for (when, mode) in [("Before", &a.before), ("Start", &a.start), ("End", &a.end)] {
            let label = match mode {
                AlertMode::Default => continue,
                AlertMode::Both => mode_name("both"),
                AlertMode::Popup => mode_name("popup"),
                AlertMode::Sound => mode_name("sound"),
                AlertMode::Off => mode_name("off"),
            };
            parts.push(format!("{when}: {}", label.to_lowercase()));
        }
        if a.sound != "default" {
            parts.push(self.sound_name(&a.sound).to_owned());
        }
        if parts.is_empty() {
            "App defaults".into()
        } else {
            parts.join(" · ")
        }
    }

    pub fn settings<'a>(
        &'a self,
        e: &'a Editor,
        compact: bool,
    ) -> iced::widget::Column<'a, Message> {
        match self.settings_tab {
            Tab::Appearance => self.appearance_settings(compact),
            Tab::Timetable => self.timetable_settings(compact),
            Tab::Activities => self.activities_settings(),
            Tab::Reminders => self.reminders_settings(e, compact),
            Tab::System => self.system_settings(compact),
        }
    }
}
