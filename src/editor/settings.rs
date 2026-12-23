use super::*;
use crate::files::FileAction;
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
            if *mode != AlertMode::Default {
                let id = serde_json::to_value(mode).unwrap();
                parts.push(format!(
                    "{when}: {}",
                    mode_name(id.as_str().unwrap()).to_lowercase()
                ));
            }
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
        let p = &self.session.data.preferences;
        match self.settings_tab {
            Tab::Appearance => {
                let theme = p["theme"].as_str().unwrap_or("system");
                let colors = segments(
                    [("Dark", "dark"), ("Light", "light"), ("System", "system")]
                        .map(|(label, value)| (label, theme == value, set("theme", value))),
                );
                let blocks = column![preference_row(
                    "Dim past blocks",
                    switch(self.grid.dim_past).on_toggle(|v| set("dimPastBlocks", v))
                )]
                .push(preference_row(
                    "Start and end times",
                    switch(self.grid.times).on_toggle(|v| set("blockTimes", v)),
                ))
                .push(preference_row(
                    "Descriptions",
                    select_width(
                        160,
                        p["descriptionDisplay"]
                            .as_str()
                            .unwrap_or("none")
                            .to_owned(),
                        [
                            ("None", "none"),
                            ("In block", "block"),
                            ("Right-click menu", "menu"),
                        ]
                        .map(|(a, b)| (a.to_owned(), b.to_owned())),
                        |v| set("descriptionDisplay", v),
                    ),
                ))
                .push(preference_row(
                    "Compact links",
                    switch(self.grid.compact_links).on_toggle(|v| set("compactLinks", v)),
                ));
                pair(
                    compact,
                    column![
                        section("Theme", column![preference_row("Color scheme", colors)]),
                        section(
                            "Details",
                            column![
                                preference_row(
                                    "Activity icons",
                                    switch(self.grid.icons).on_toggle(|v| set("blockIcons", v))
                                ),
                                preference_row(
                                    "Note bubbles",
                                    switch(self.grid.notes).on_toggle(|v| set("blockNotes", v))
                                ),
                                preference_row(
                                    "Emoji reactions",
                                    switch(self.grid.reactions)
                                        .on_toggle(|v| set("blockReactions", v))
                                )
                            ]
                        )
                    ]
                    .spacing(20),
                    section("Timetable blocks", blocks),
                )
            }
            Tab::Timetable => {
                let first = self.session.first_day();
                let calendar = column![
                    preference_row(
                        "Week starts",
                        segments([
                            ("Monday", first == 1, set("firstDay", 1)),
                            ("Sunday", first == 0, set("firstDay", 0))
                        ])
                    ),
                    preference_row(
                        "Time format",
                        segments([
                            ("12-hour", self.grid.twelve, set("clock", "12")),
                            ("24-hour", !self.grid.twelve, set("clock", "24"))
                        ])
                    ),
                ]
                .push(preference_row(
                    "Snap interval",
                    select(
                        self.grid.snap,
                        [5, 10, 15, 30, 60].map(|n| (format!("{n} minutes"), n)),
                        |n| set("snap", n),
                    ),
                ))
                .push(preference_row(
                    "Active range",
                    select(
                        p["activeRange"].as_f64().unwrap_or(1.),
                        dawkly_core::scale::RATIOS.map(|n| {
                            (
                                if n == 1. {
                                    "Off".into()
                                } else {
                                    format!("{n}×")
                                },
                                n,
                            )
                        }),
                        |v| set("activeRange", v),
                    ),
                ))
                .push(preference_row(
                    "Count overlapping blocks separately",
                    switch(!p["deduplicatePlannedTime"].as_bool().unwrap_or(false))
                        .on_toggle(|v| set("deduplicatePlannedTime", !v)),
                ));

                let mouse = column![preference_row(
                    "Locate now with a mouse wiggle",
                    switch(self.grid.wiggle).on_toggle(|v| set("wiggle", v))
                )];
                let modified = ACTIONS.iter().any(|(k, _, _)| hidden(p, k));
                let mut menu = column![row![
                    heading("Right-click menu").size(15),
                    space().width(Length::Fill),
                    button(text("Reset").size(13))
                        .padding([2, 6])
                        .style(crate::view::action_style)
                        .on_press_maybe(modified.then(|| set("hiddenBlockActions", json!([]))))
                ]
                .align_y(Alignment::Center)]
                .spacing(3);
                for (key, label, _) in ACTIONS {
                    menu = menu.push(highlight(
                        container(
                            checkbox(!hidden(p, key))
                                .label(label)
                                .width(Length::Fill)
                                .size(16)
                                .text_size(14)
                                .on_toggle(move |_| {
                                    Message::Preference(Preference::ToggleAction(key))
                                }),
                        )
                        .padding([6, 6]),
                    ));
                }
                pair(
                    compact,
                    column![section("Calendar", calendar), section("Mouse", mouse)].spacing(22),
                    menu,
                )
            }
            Tab::Activities => self.library(),
            Tab::Reminders => self.reminder_settings(e, compact),
            Tab::System => {
                let startup = if crate::platform::host::installed() {
                    let mut col = column![].push(preference_row(
                        "Start at sign-in",
                        switch(self.startup).on_toggle(Message::Startup),
                    ));
                    if self.startup_blocked {
                        col = col.push(
                            container(
                                text("Disabled in Windows Startup Apps (Task Manager). Re-enable Dawkly there to start automatically.")
                                    .size(12)
                                    .color(crate::style::colors(self.dark()).danger),
                            )
                            .padding([2, 6]),
                        );
                    }
                    Some(col.push(preference_row(
                        "When Dawkly starts",
                        options(
                            "startupMode",
                            p["startupMode"].as_str().unwrap_or("smart"),
                            &[
                                ("Smart daily", "smart"),
                                ("Always open", "open"),
                                ("Always tray", "tray"),
                            ],
                        ),
                    )))
                } else {
                    None
                };
                let data = column![]
                    .push(preference_row(
                        "Backup and restore",
                        row![
                            small_button("Export…", Message::File(FileAction::Backup)),
                            small_button("Restore…", Message::File(FileAction::Restore))
                        ]
                        .spacing(6),
                    ))
                    .push(preference_row(
                        "Date range",
                        row![
                            small_button("Export…", Message::Panel(Panel::Export)),
                            small_button("Import…", Message::File(FileAction::Import))
                        ]
                        .spacing(6),
                    ))
                    .push(preference_row(
                        "Data folder",
                        small_button("Open folder", Message::Folder),
                    ))
                    .push(preference_row(
                        "App preferences",
                        small_button("Reset preferences", Message::Panel(Panel::Reset)),
                    ));

                let data = section("Data", data);
                if let Some(startup) = startup {
                    pair(compact, section("Startup", startup), data)
                } else {
                    column![data]
                }
            }
        }
    }

    fn reminder_settings<'a>(
        &'a self,
        e: &'a Editor,
        compact: bool,
    ) -> iced::widget::Column<'a, Message> {
        let p = &self.session.data.preferences;
        let planning_time = if e.panel == Panel::Settings {
            e.planning_time.clone()
        } else {
            self.planning_time()
        };

        let enabled = p["notifications"].as_bool().unwrap_or(true);
        let mut c = column![].push(preference_row(
            "Activity reminders",
            switch(enabled).on_toggle(|v| set("notifications", v)),
        ));
        if enabled {
            c = c.push(preference_row(
                "Custom sound",
                crate::view::hint(
                    small_button("Import WAV…", Message::File(FileAction::Sound)),
                    "WAV, up to 10 seconds",
                ),
            ));
            let slider = |key: &'static str, default, range| {
                let value = e
                    .slider
                    .filter(|(k, _)| *k == key)
                    .map(|(_, v)| v)
                    .unwrap_or_else(|| p[key].as_u64().unwrap_or(default) as u16);
                row![
                    iced::widget::slider(range, value, move |v| Message::Field(Field::Slider(
                        key, v
                    )))
                    .width(92)
                    .on_release(Message::CommitSlider),
                    text(value.to_string()).size(14).width(31)
                ]
                .align_y(Alignment::Center)
                .spacing(10)
            };
            if !self.sounds.is_empty() {
                c = c.push(preference_row(
                    "Custom sound volume (%)",
                    slider("reminderVolume", 60, 0..=100),
                ));
                for sound in &self.sounds {
                    let editing = e
                        .sound_rename
                        .as_ref()
                        .filter(|(id, _)| id == &sound.id);
                    let row_content = if let Some((_, draft)) = editing {
                        row![
                            crate::text_menu::input(
                                text_input("Sound name", draft)
                                    .on_input(Message::SoundRenameInput)
                                    .on_submit(Message::SoundRenameCommit)
                            ),
                            small_button("Save", Message::SoundRenameCommit)
                                .style(crate::style::primary),
                            small_button("Cancel", Message::SoundRenameStart(None)),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center)
                    } else {
                        row![
                            text(&sound.name).size(14).width(Length::Fill),
                            small_button("Play", Message::PreviewSound(sound.id.clone()))
                                .style(crate::view::action_style),
                            small_button(
                                "Rename",
                                Message::SoundRenameStart(Some((
                                    sound.id.clone(),
                                    sound.name.clone(),
                                ))),
                            )
                            .style(crate::view::action_style),
                            small_button("Delete", Message::SoundDelete(sound.id.clone()))
                                .style(crate::view::action_style),
                        ]
                        .spacing(4)
                        .align_y(Alignment::Center)
                    };
                    c = c.push(highlight(container(row_content).padding([4, 6])));
                }
            }
            for (event, label) in [
                ("start", "At the start"),
                ("before", "Before the block"),
                ("end", "At the end"),
            ] {
                let fallback = defaults(event);
                let current = &p["reminderDefaults"][event];
                let mode = current["mode"]
                    .as_str()
                    .unwrap_or(fallback["mode"].as_str().unwrap());
                let sound = current["sound"]
                    .as_str()
                    .unwrap_or(dawkly_core::WINDOWS_DEFAULT);
                let modes = select_width(
                    174,
                    mode.to_owned(),
                    ["off", "popup", "sound", "both"].map(|v| (mode_name(v).into(), v.to_owned())),
                    move |v| Message::Preference(Preference::Default(event, "mode", v)),
                );
                c = c.push(preference_row(label, modes));
                if matches!(mode, "both" | "sound") {
                    let sounds = [
                        ("Windows default".into(), dawkly_core::WINDOWS_DEFAULT.to_owned()),
                        ("Silent".into(), "silent".to_owned()),
                    ]
                    .into_iter()
                    .chain(self.sounds.iter().map(|s| (s.name.clone(), s.id.clone())));
                    let controls = row![]
                        .spacing(5)
                        .align_y(Alignment::Center)
                        .push(select_width(150, sound.to_owned(), sounds, move |v| {
                            Message::Preference(Preference::Default(event, "sound", v))
                        }))
                        .push(small_button("Play", Message::PreviewSound(sound.into())));
                    c = c.push(preference_row("Sound", controls));
                }
                if event == "before" && mode != "off" {
                    c = c.push(preference_row(
                        "Minutes before",
                        slider("advanceMinutes", 5, 1..=120),
                    ));
                }
            }
        }
        let planning = p["planningAction"].as_str().unwrap_or("open");
        let reminders = section("Block reminders", c);
        let mut c = column![].push(preference_row(
            "Reminder action",
            options(
                "planningAction",
                planning,
                &[
                    ("Open timetable", "open"),
                    ("Notification only", "notification"),
                    ("Off", "off"),
                ],
            ),
        ));
        if planning != "off" {
            c = c
                .push(preference_row(
                    "Day",
                    select(
                        p["planningDay"].as_u64().unwrap_or(0),
                        [
                            "Sunday",
                            "Monday",
                            "Tuesday",
                            "Wednesday",
                            "Thursday",
                            "Friday",
                            "Saturday",
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, d)| (d.into(), i as u64)),
                        |v| set("planningDay", v),
                    ),
                ))
                .push(preference_row(
                    "Time",
                    row![
                        crate::text_menu::input(
                            text_input("HH:MM", &planning_time)
                                .on_input(|s| Message::Field(Field::PlanningTime(s)))
                                .on_submit(Message::Save)
                                .width(132)
                                .size(14)
                        ),
                        datetime::clock_button(&planning_time, datetime::Target::Planning)
                    ]
                    .align_y(Alignment::Center),
                ));
        }

        pair(compact, reminders, section("Weekly planning", c))
    }
}
