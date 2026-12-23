use super::{
    defaults, highlight, mode_name, options, pair, preference_row, section, select, select_width,
    set, small_button, switch,
};
use crate::{
    editor::{datetime, Editor, Field, Panel},
    files::FileAction,
    App, Message, Preference,
};
use iced::{
    widget::{column, container, row, text, text_input},
    Alignment, Length,
};

impl App {
    pub(super) fn reminders_settings<'a>(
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
                    text(value.to_string()).size(14).width(31),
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
                    let editing = e.sound_rename.as_ref().filter(|(id, _)| id == &sound.id);
                    let row_content = if let Some((_, draft)) = editing {
                        row![
                            crate::text_menu::input(
                                text_input("Sound name", draft)
                                    .on_input(Message::SoundRenameInput)
                                    .on_submit(Message::SoundRenameCommit),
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
                        (
                            "Windows default".into(),
                            dawkly_core::WINDOWS_DEFAULT.to_owned(),
                        ),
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
                                .size(14),
                        ),
                        datetime::clock_button(&planning_time, datetime::Target::Planning),
                    ]
                    .align_y(Alignment::Center),
                ));
        }

        pair(compact, reminders, section("Weekly planning", c))
    }
}
