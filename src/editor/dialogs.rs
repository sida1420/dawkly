use super::{
    color,
    forms::{dialog_button, duration, save_actions, ACTION_HEIGHT},
    picker, planning, popup, settings, App, Editor, Field, Message, Panel, Selection,
};
use dawkly_core::calendar::planned_time_with_options;
use iced::{
    widget::{checkbox, column, container, row, space, text},
    Alignment, Color, Element, Length,
};

const ANALYZE_WIDTH: u32 = 446;
const REPEAT_WIDTH: u32 = 328;

impl App {
    pub(super) fn dialog_panel<'a>(
        &'a self,
        e: &'a Editor,
        footer: &mut Option<iced::widget::Row<'a, Message>>,
    ) -> (&'static str, iced::widget::Column<'a, Message>) {
        let first = self.grid.first_selected();
        let data = &self.session.data;
        let schedule = &data.schedule;
        let mut body = column![].spacing(6);
        let title = match e.panel {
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
                    *footer = Some(save_actions());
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
                *footer = Some(save_actions());
                "Edit time"
            }
            Panel::Transfer => {
                if let Some(draft) = &e.transfer {
                    body = draft.controls(!self.grid.ghosts.is_empty());
                }
                "Move or copy"
            }
            Panel::Color | Panel::Alerts => {
                let is_color = e.panel == Panel::Color;
                body = body.push(if is_color {
                    color::palette(e)
                } else {
                    self.alert_options(e)
                });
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
                *footer = Some(save_actions());
                if is_color {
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
            | Panel::CopyWeek => return self.planning_panel(e, footer),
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
                    let bar_color = a.color.parse::<Color>().unwrap_or(Color::WHITE);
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
                                        bar: bar_color.into(),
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
                    body = body
                        .push(
                            text(format!(
                                "Remove {} from saved activities? Existing blocks will stay in your timetable.",
                                a.name
                            ))
                            .size(14),
                        )
                        .push(row![
                            dialog_button("Cancel").on_press(Message::Cancel),
                            dialog_button("Remove")
                                .style(crate::style::primary)
                                .on_press(Message::Library(a.id.clone(), true))
                        ]);
                }
                "Remove activity"
            }
            Panel::Activity => {
                body = self.activity_editor(e);
                *footer = Some(save_actions());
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
            Panel::Edit
            | Panel::Help
            | Panel::Menu
            | Panel::MenuDescription
            | Panel::Slot
            | Panel::More => {
                unreachable!()
            }
        };
        (title, body)
    }

    pub(super) fn panel_shell<'a>(
        &'a self,
        e: &'a Editor,
        title: &'static str,
        body: iced::widget::Column<'a, Message>,
        footer: Option<iced::widget::Row<'a, Message>>,
    ) -> Element<'a, Message> {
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
        let width = if matches!(e.panel, Panel::Edit | Panel::Slot) {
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
        };
        let pane = container(panel)
            .width(width)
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
