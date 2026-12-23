use super::{App, Message, Panel};
use chrono::{Datelike, Duration, Local};
use dawkly_core::calendar::DAY;
use iced::{
    widget::{button, column, container, responsive, row, space, stack, text},
    window, Alignment, Color, Element, Length, Padding,
};
pub const SHEET_RADIUS: f32 = 7.;
// Only the gap between the left and right controls is draggable.
pub const TOOLBAR_INSETS: (i32, i32) = (252, 108);
impl App {
    // Windows exposes the title to Alt+Tab and UI Automation. Keep private notes out of it.
    pub fn title(&self, id: window::Id) -> String {
        const NAME: &str = "Dawkly";
        if self.popup == Some(id) {
            return format!("{NAME} · Tray");
        }
        let focus = self
            .grid
            .focus
            .or_else(|| self.grid.selected.first().copied());
        let date = |t: i64| {
            chrono::DateTime::from_timestamp(t * 60, 0)
                .map(|d| d.format("%a %b %e").to_string())
                .unwrap_or_default()
        };
        let mut label = NAME.to_owned();
        if self.copy_focus {
            label.push_str(" · Copy previous week");
        } else if let Some(i) = focus.filter(|&i| i < self.grid.blocks.len()) {
            let b = &self.grid.blocks[i];
            let state = if self.grid.selected.contains(&i) {
                "selected"
            } else {
                "focused"
            };
            label.push_str(&format!(
                " · {} {state} · {} · {} - {}",
                date(self.grid.segment_start(i)),
                self.grid.name(b),
                self.grid.time(b.start.rem_euclid(DAY)),
                self.grid.time(b.end.rem_euclid(DAY))
            ));
        } else if let Some(t) = self.grid.slot {
            label.push_str(&format!(
                " · Empty slot · {} {}",
                date(t),
                self.grid.time(t.rem_euclid(DAY))
            ));
        }
        if let Some(e) = &self.editor {
            label.push_str(" · ");
            label.push_str(match e.panel {
                Panel::Note => "Edit note",
                Panel::Details => "Edit block",
                Panel::Create => "Add block",
                Panel::Time => "Edit time",
                Panel::Transfer => "Move or copy",
                Panel::Repeat => "Repeat",
                Panel::Settings => "Settings",
                Panel::Emoji => "Emoji",
                Panel::Edit => "Edit",
                Panel::Help => "Keyboard shortcuts",
                Panel::Menu => "Block actions",
                Panel::MenuDescription => "Description",
                Panel::Slot => "Time slot",
                Panel::More => "More actions",
                Panel::Import => "Import range",
                Panel::Export => "Export range",
                Panel::Suggestions => "Analyze",
                Panel::Remove => "Delete activity",
                Panel::Activity => "Activity",
                Panel::Reset => "Reset preferences",
                Panel::Color => "Edit color",
                Panel::Alerts => "Notifications",
                Panel::Stats => "Planned time",
                Panel::CopyWeek => "Copy previous week",
                Panel::Restore => "Restore backup",
            });
            if let Some(i) = e.menu_focus {
                if e.panel == Panel::CopyWeek {
                    if let Some((name, _)) = self.copy_controls(e).get(i) {
                        label.push_str(" · ");
                        label.push_str(name);
                    }
                } else if let Some((name, _, msg)) = self.menu_targets(e.panel).get(i) {
                    label.push_str(" · ");
                    label.push_str(name);
                    if matches!(msg,Message::History(redo) if !self.session.available(*redo,false))
                    {
                        label.push_str(" unavailable");
                    }
                }
            } else if let Some(i) = e
                .marked
                .filter(|_| matches!(e.panel, Panel::Menu | Panel::More))
            {
                label.push_str(" · ");
                let quick = self.session.data.schedule.ranked_reactions();
                if let Some(&icon) = quick.get(i) {
                    label.push_str(crate::activity_icon::name(icon));
                    if self
                        .grid
                        .first_selected()
                        .and_then(|b| b.profile.reaction.as_deref())
                        == Some(icon)
                    {
                        label.push_str(" selected");
                    }
                } else {
                    label.push_str("More emoji");
                }
            }
        }
        label
    }
    fn toolbar(&self, settings: bool) -> Element<'static, Message> {
        let active = self.editor.as_ref().map(|e| e.panel);
        let item = |name: &'static str,
                    content: Element<'static, Message>,
                    msg: Option<Message>,
                    selected| {
            let enabled = msg.is_some();
            let target = container(
                button(container(content).center_x(40).center_y(26))
                    .padding(0)
                    .style(move |t, s| crate::style::toolbar(t, s, selected))
                    .on_press_maybe(msg),
            )
            .center_x(48)
            .center_y(dawkly_frame::HEIGHT_DIP as f32);
            if enabled && !name.is_empty() {
                hint(target, name)
            } else {
                target.into()
            }
        };
        let mut bar = row![];
        if !settings {
            bar = bar
                .push(item(
                    "Previous week",
                    symbol('\u{E76B}').size(10).into(),
                    Some(Message::Week(-1)),
                    false,
                ))
                .push(item(
                    "Next week",
                    symbol('\u{E76C}').size(10).into(),
                    Some(Message::Week(1)),
                    false,
                ));
            if self.grid.week != self.session.current_week() {
                bar = bar.push(item(
                    "Return to today",
                    symbol('\u{E7A7}').into(),
                    Some(Message::Week(0)),
                    false,
                ));
            } else {
                bar = bar.push(space().width(48));
            }
            for (label, panel) in [("Edit", Panel::Edit), ("Help", Panel::Help)] {
                bar = bar.push(item(
                    if panel == Panel::Help {
                        "Keyboard shortcuts"
                    } else {
                        ""
                    },
                    text(label).size(13).into(),
                    Some(Message::Panel(panel)),
                    active == Some(panel),
                ));
            }
        }
        bar = bar
            .push(space().width(Length::Fill))
            .push(item(
                "Planned time",
                stats_icon(settings),
                (!settings).then_some(Message::Panel(Panel::Stats)),
                active == Some(Panel::Stats),
            ))
            .push(item(
                "Settings",
                symbol('\u{E713}').size(13).into(),
                Some(if settings {
                    Message::Cancel
                } else {
                    Message::Panel(Panel::Settings)
                }),
                settings,
            ));
        if self.integrated {
            bar = bar.push(space().width(dawkly_frame::WIDTH_DIP as f32));
        }
        bar.into()
    }
    pub fn in_settings_view(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| {
            matches!(
                e.panel,
                Panel::Settings | Panel::Activity | Panel::Remove | Panel::Reset | Panel::Restore
            ) || e.from_settings
        })
    }
    pub fn view(&self, id: window::Id) -> Element<'_, Message> {
        if self.popup == Some(id) {
            return self.tray_view();
        }
        if self.in_settings_view() {
            let e = self.editor.as_ref().unwrap();
            let page_only = e.panel == Panel::Settings;
            let title = container(self.settings_tab.header())
                .max_width(920)
                .padding([0, 20])
                .width(Length::Fill);
            let mut page = column![
                container(self.toolbar(true)).padding([0, 12]),
                container(title)
                    .padding(iced::Padding::default().right(15))
                    .center_x(Length::Fill),
                iced::widget::rule::horizontal(1).style(|theme| iced::widget::rule::Style {
                    color: crate::style::palette(theme).grid,
                    ..iced::widget::rule::default(theme)
                })
            ];
            if page_only {
                if let Some(error) = &self.error {
                    page = page.push(text(error).size(13));
                }
            }
            let settings = page.push(responsive(move |size| {
                let body = container(self.settings(e, size.width < 710.).padding([22, 20]))
                    .max_width(920)
                    .width(Length::Fill);
                crate::style::scroll(
                    container(body)
                        .padding(iced::Padding::default().right(3))
                        .center_x(Length::Fill),
                )
                .id("settings-page")
                .height(Length::Fill)
                .into()
            }));
            let mut layers = stack![settings];
            if !page_only {
                layers = layers
                    .push(
                        iced::widget::mouse_area(
                            container(space())
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .style(|_| container::Style {
                                    background: Some(Color::from_rgba(0., 0., 0., 0.35).into()),
                                    ..Default::default()
                                }),
                        )
                        .on_press(Message::Cancel)
                        .on_right_press(Message::Cancel),
                    )
                    .push(self.panel(e));
            }
            return self.with_picker(e, layers);
        }
        let bar = self.toolbar(false);
        let today = Local::now().date_naive();
        let monday = today
            + Duration::days(
                self.grid.week / DAY - dawkly_core::scheduler::local_day(Local::now()),
            );
        let header_font = iced::Font {
            weight: iced::font::Weight::Semibold,
            ..Default::default()
        };
        let c = crate::style::colors(self.dark());
        let divider = |color: Color| {
            container(space())
                .height(45)
                .width(1)
                .style(move |_| container::Style {
                    background: Some(color.into()),
                    ..Default::default()
                })
        };
        let mut headers = row![space().width(self.grid.gutter() - 1.), divider(c.grid)];
        for d in 0..7 {
            let day = monday + Duration::days(d);
            let label = day
                .format(if d == 0 || day.day() == 1 {
                    "%b %-d"
                } else {
                    "%-d"
                })
                .to_string();
            let current = today == day;
            let bg = if current {
                c.soft
            } else {
                c.day_surface(day.weekday().number_from_monday() > 5)
            };
            let labels = column![
                text(day.format("%a").to_string())
                    .font(header_font)
                    .size(11)
                    .color(if current { c.accent_ink } else { c.secondary }),
                text(label).font(header_font).size(13).color(if current {
                    c.accent_ink
                } else {
                    c.text
                })
            ]
            .align_x(Alignment::Center)
            .spacing(1);
            let mut cell = row![container(stack![
                container(labels).center(Length::Fill),
                container(
                    container(space())
                        .width(Length::Fill)
                        .height(2)
                        .style(move |_| container::Style {
                            background: current.then_some(c.accent.into()),
                            ..Default::default()
                        })
                )
                .align_bottom(Length::Fill)
            ])
            .width(Length::Fill)
            .height(45)
            .style(move |_| container::Style {
                background: Some(bg.into()),
                border: iced::border::rounded(
                    iced::border::Radius::default().top_right(if d == 6 {
                        SHEET_RADIUS - 1.
                    } else {
                        0.
                    })
                ),
                ..Default::default()
            })];
            if d < 6 {
                cell = cell.push(divider(c.grid));
            }
            headers = headers.push(cell.width(Length::FillPortion(1)));
        }
        let mut content = column![bar];
        let strip = |tools: iced::widget::Row<'static, Message>| {
            container(
                container(tools)
                    .padding(Padding {
                        top: 5.,
                        bottom: 5.,
                        left: 11.,
                        right: 7.,
                    })
                    .style(crate::style::panel),
            )
            .padding(Padding::default().bottom(6))
        };
        use crate::editor::settings::small_button;
        if self.planning {
            let copy = small_button("Copy previous week", Message::QuickCopy);
            let copy = iced::widget::mouse_area(if self.copy_focus {
                copy.style(crate::style::selected)
            } else {
                copy
            })
            .on_enter(Message::CopyHover(true))
            .on_exit(Message::CopyHover(false));
            let mut tools = row![
                text("Planning mode").size(13),
                space().width(Length::Fill),
                copy
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if self.planning_target() && self.runtime.prompt.as_ref().is_some_and(|p| p.can_snooze)
            {
                tools = tools.push(small_button("Remind in 1 hour", Message::FinishPlan(true)));
            }
            content = content.push(strip(tools.push(small_button("Done", Message::Planning))));
        } else if let Some(p) = &self.runtime.prompt {
            let mut banner = row![
                text("Plan your week").size(13),
                space().width(Length::Fill),
                small_button("Open week", Message::PlanWeek)
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            if p.can_snooze {
                banner = banner.push(small_button("Remind in 1 hour", Message::FinishPlan(true)));
            }
            content = content.push(strip(
                banner.push(small_button("Dismiss", Message::FinishPlan(false))),
            ));
        }
        let sheet = column![
            headers,
            container(space())
                .height(1)
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(c.line.into()),
                    ..Default::default()
                }),
            responsive(move |size| self.timetable(size))
        ];
        content = content.push(container(sheet).padding(1).style(|t| {
            container::Style {
                border: iced::border::rounded(SHEET_RADIUS)
                    .width(1)
                    .color(crate::style::palette(t).line),
                background: Some(crate::style::palette(t).timetable.into()),
                ..Default::default()
            }
        }));
        if self.editor.as_ref().is_none_or(|e| e.panel == Panel::Note) {
            if let Some(error) = &self.error {
                content = content.push(text(error).size(13));
            }
        }
        let base = container(content).padding(Padding {
            bottom: 8.,
            left: 12.,
            right: 12.,
            top: 0.,
        });

        if let Some(e) = self.editor.as_ref().filter(|e| e.panel != Panel::Note) {
            let dismiss = if e.panel == Panel::MenuDescription {
                Message::Save
            } else {
                Message::Cancel
            };
            let backdrop =
                iced::widget::mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .interaction(iced::mouse::Interaction::Idle)
                    .on_press(dismiss.clone())
                    .on_right_press(dismiss);
            let mut layers = stack![base];
            if let Some(parent) = &e.analysis {
                layers = layers.push(self.panel(parent));
            }
            self.with_picker(e, layers.push(backdrop).push(self.panel(e)))
        } else {
            base.into()
        }
    }
}
fn stats_icon(disabled: bool) -> Element<'static, Message> {
    let rect = move |w, h| {
        container(space())
            .width(w)
            .height(h)
            .style(move |t: &iced::Theme| {
                let color =
                    crate::style::palette(t)
                        .menu
                        .scale_alpha(if disabled { 0.5 } else { 1. });
                container::Style {
                    background: Some(color.into()),
                    ..Default::default()
                }
            })
    };
    column![
        row![rect(2, 4), rect(2, 7), rect(2, 10)]
            .spacing(2)
            .align_y(Alignment::End),
        rect(10, 1)
    ]
    .spacing(1)
    .into()
}

pub fn action_style(theme: &iced::Theme, status: button::Status) -> button::Style {
    let mut style = button::text(theme, status);
    if matches!(status, button::Status::Hovered | button::Status::Pressed) {
        let c = crate::style::palette(theme);
        style.text_color = c.accent_ink;
        style.background = Some(c.soft.into());
        style.border = iced::border::rounded(5);
    }
    style
}
pub fn action(label: &str, message: Message) -> iced::widget::Button<'_, Message> {
    button(text(label).size(if label.chars().count() == 1 { 22 } else { 14 }))
        .style(action_style)
        .on_press(message)
}
pub fn hint<'a>(control: impl Into<Element<'a, Message>>, name: &'a str) -> Element<'a, Message> {
    iced::widget::tooltip(
        control,
        container(text(name).size(12)).padding([3, 6]),
        iced::widget::tooltip::Position::Bottom,
    )
    .delay(std::time::Duration::from_millis(550))
    .gap(5)
    .padding(0)
    .snap_within_viewport(true)
    .style(crate::style::panel)
    .into()
}
pub fn symbol<'a>(icon: char) -> iced::widget::Text<'a> {
    text(icon.to_string())
        .size(13)
        .font(iced::Font::with_name("Segoe MDL2 Assets"))
}
pub fn glyph<'a>(icon: char, message: Message) -> iced::widget::Button<'a, Message> {
    button(container(symbol(icon)).center(32))
        .style(button::text)
        .padding(0)
        .on_press(message)
}
