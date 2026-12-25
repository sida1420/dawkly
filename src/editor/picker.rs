use super::*;
use crate::activity_icon;
use crate::session::id;
use dawkly_core::activity::Choice;
use iced::widget::column;
use iced::Task;

const ROW_HEIGHT: f32 = 28.;
pub fn reveal_choice(index: usize) -> Task<Message> {
    iced::widget::operation::scroll_to(
        "suggestions",
        iced::widget::scrollable::AbsoluteOffset {
            x: 0.,
            y: ROW_HEIGHT * index.saturating_sub(2) as f32,
        },
    )
}
fn with_icon<'a>(
    icon: Option<&str>,
    title: iced::widget::Text<'a>,
    size: u32,
) -> Element<'a, Message> {
    match icon {
        Some(key) => row![activity_icon::button_icon(key, size), title]
            .spacing(5)
            .align_y(Alignment::Center)
            .into(),
        None => title.into(),
    }
}
pub fn create_activity<'a>(name: &str, marked: bool) -> iced::widget::Button<'a, Message> {
    let b = button(
        text(format!("+  Create new activity “{}”", name.trim()))
            .size(13)
            .wrapping(iced::widget::text::Wrapping::None),
    )
    .width(Length::Fill)
    .height(ROW_HEIGHT)
    .padding([4, 6])
    .on_press(Message::CreateActivity);
    if marked {
        b
    } else {
        b.style(crate::view::action_style)
    }
}
pub fn active(
    marked: Option<usize>,
    choices: &dawkly_core::activity::Suggestions<'_>,
) -> Option<usize> {
    marked.or_else(|| {
        choices.default.filter(|&i| {
            matches!(
                choices.options.get(i),
                Some(Choice::Select(_) | Choice::Restore(_) | Choice::OneOff(_))
            )
        })
    })
}
pub fn suggestions<'a>(options: Vec<Choice<'a>>, marked: Option<usize>) -> Element<'a, Message> {
    let mut items = column![];
    let height = options.len().min(6) as f32 * ROW_HEIGHT;
    for (i, choice) in options.into_iter().enumerate() {
        let (symbol, icon) = match &choice {
            Choice::Create(_) => (container(text("+").size(14)).center_x(10).into(), None),
            Choice::OneOff(_) => (container(text("•").size(14)).center_x(10).into(), None),
            Choice::Restore(a) | Choice::Select(a) => (
                super::color::activity_swatch(a.color.parse().unwrap_or(Color::WHITE)),
                a.profile.icon.as_deref(),
            ),
        };
        let (label, msg) = self::options(choice);
        let item = button(
            row![
                symbol,
                with_icon(
                    icon,
                    text(label)
                        .size(13)
                        .wrapping(iced::widget::text::Wrapping::None),
                    14
                )
            ]
            .height(Length::Fill)
            .align_y(Alignment::Center)
            .spacing(8),
        )
        .padding([4, 6])
        .width(Length::Fill)
        .height(ROW_HEIGHT)
        .on_press(msg);
        let item = item.style(move |t, status| {
            crate::view::action_style(
                t,
                if Some(i) == marked {
                    button::Status::Hovered
                } else {
                    status
                },
            )
        });
        items = items.push(iced::widget::mouse_area(item).on_enter(Message::HighlightChoice(i)));
    }
    crate::style::scroll(items)
        .id("suggestions")
        .height(height)
        .into()
}
pub fn options(choice: Choice<'_>) -> (String, Message) {
    match choice {
        Choice::OneOff(name) => (format!("Create new block “{name}”"), Message::UseTitle),
        Choice::Create(name) => (
            format!("Create new activity “{name}”"),
            Message::CreateActivity,
        ),
        Choice::Restore(a) => (
            format!("Restore “{}”", a.name),
            Message::Choose(a.id.clone()),
        ),
        Choice::Select(a) => (a.name.clone(), Message::Choose(a.id.clone())),
    }
}
impl App {
    pub fn draft_range(&self, e: &Editor, a: Option<&Activity>) -> (i64, i64) {
        if e.panel != Panel::Create || self.grid.slot.is_none() {
            return e.range;
        }
        let t = e.range.0;
        let duration = a.map_or(60, |a| {
            a.suggested_duration(
                t,
                &self
                    .session
                    .data
                    .schedule
                    .in_range(t, t + dawkly_core::calendar::DAY),
            )
        });
        (t, t + duration)
    }
    pub fn preview_choice(&mut self) {
        let Some(e) = self.editor.as_ref().filter(|e| e.panel == Panel::Create) else {
            return;
        };
        let options = self
            .session
            .data
            .schedule
            .suggestions(&e.name, &self.session.scores);
        let selected = active(e.marked, &options).and_then(|i| options.options.get(i));
        let fallback = Activity {
            id: String::new(),
            name: e.name.clone(),
            color: COLORS[self.session.data.schedule.activities.len() % COLORS.len()].into(),
            profile: Default::default(),
        };
        let activity = match selected {
            Some(Choice::Select(a) | Choice::Restore(a)) => *a,
            _ => &fallback,
        };
        let (a, b) = self.draft_range(e, Some(activity));
        let draft = if activity.id.is_empty() {
            Block::titled(
                String::new(),
                activity.name.clone(),
                activity.color.clone(),
                a,
                b,
            )
        } else {
            Block::for_activity(String::new(), activity, a, b)
        };
        if self.grid.slot.is_some() {
            self.grid.preview(vec![draft], false);
        } else {
            self.grid.creation_preview(draft);
        }
    }
    pub fn picker_key(&mut self, tab: bool, back: bool) -> Task<Message> {
        let Some(e) = self.editor.as_mut() else {
            return Task::none();
        };
        let choices = self
            .session
            .data
            .schedule
            .suggestions(&e.name, &self.session.scores);
        let len = choices.options.len();
        let current = active(e.marked, &choices);
        if tab {
            if !matches!(e.choice, Selection::Typing) {
                return iced::widget::operation::focus("description");
            }
            if len > 0 {
                e.marked = Some(match current {
                    Some(i) if back => (i + len - 1) % len,
                    Some(i) => (i + 1) % len,
                    None if back => len - 1,
                    None => 0,
                });
            }
            let marked = e.marked.unwrap_or_default();
            self.preview_choice();
            return iced::widget::operation::focus("activity").chain(reveal_choice(marked));
        }
        if !matches!(e.choice, Selection::Typing) {
            return iced::widget::operation::focus("description");
        }
        if let Some(c) = current.and_then(|i| choices.options.into_iter().nth(i)) {
            let message = options(c).1;
            return self.update(message);
        }
        if e.name.trim().is_empty() {
            Task::none()
        } else {
            self.update(Message::UseTitle)
        }
    }
    pub fn edit_activity(&mut self, key: Option<String>) -> Task<Message> {
        let mut e = Editor::new(Panel::Activity, (0, 0));
        let activities = &self.session.data.schedule;
        let a = key
            .and_then(|key| activities.activity(&key).cloned())
            .unwrap_or_else(|| Activity {
                id: id(),
                name: String::new(),
                color: COLORS[activities.activities.len() % COLORS.len()].into(),
                profile: Default::default(),
            });
        e.name = a.name.clone();
        e.color = a.color.clone();
        e.description =
            text_editor::Content::with_text(a.profile.description.as_deref().unwrap_or(""));
        e.alerts = a.profile.alerts.clone().unwrap_or_default();
        e.duration = a
            .profile
            .default_duration
            .map(|n| n.to_string())
            .unwrap_or_default();
        e.icon = a.profile.icon.clone();
        e.activity = Some(a);
        self.editor = Some(e);
        iced::widget::operation::focus("activity")
    }
    pub fn history_button<'a>(
        &self,
        redo: bool,
        library: bool,
    ) -> iced::widget::Button<'a, Message> {
        button(text(if redo { "Redo" } else { "Undo" }).size(13))
            .height(if library { 29 } else { 35 })
            .padding(if library { 5 } else { 9 })
            .style(crate::view::action_style)
            .on_press_maybe(
                self.session
                    .available(redo, library)
                    .then_some(Message::History(redo)),
            )
    }
    pub fn library<'a>(&'a self) -> iced::widget::Column<'a, Message> {
        let mut c = column![row![
            settings::heading("Saved activities").size(15),
            space().width(Length::Fill),
            self.history_button(false, true),
            self.history_button(true, true),
            settings::small_button("Add activity", Message::Activity(None))
        ]
        .align_y(Alignment::Center)]
        .spacing(12);
        c = c.push(
            row![
                crate::text_menu::input(
                    text_input("Search saved activities", &self.library_query)
                        .on_input(Message::LibraryQuery)
                ),
                settings::highlight(
                    checkbox(self.show_archived)
                        .label("Show archived")
                        .text_size(14)
                        .on_toggle(Message::ShowArchived)
                )
            ]
            .spacing(10)
            .align_y(Alignment::Center),
        );
        let query = dawkly_core::activity::name_key(&self.library_query);
        let mut saved: Vec<_> = self
            .session
            .data
            .schedule
            .activities
            .iter()
            .filter(|a| {
                a.profile.removed_from_library != Some(true)
                    && (self.show_archived || a.profile.archived != Some(true))
                    && dawkly_core::activity::name_key(&a.name).contains(&query)
            })
            .collect();
        saved.sort_by_key(|a| a.profile.archived == Some(true));
        if saved.is_empty() {
            return c.push(
                text(if self.library_query.is_empty() {
                    "No saved activities."
                } else {
                    "No matching activities."
                })
                .size(14),
            );
        }
        let mut rows = column![];
        for a in saved {
            let archived = a.profile.archived == Some(true);
            let mut title = text(&a.name).size(14);
            if archived {
                title = title.color(Color::from_rgb8(140, 140, 140));
            }
            rows = rows.push(settings::highlight(
                row![
                    container(super::color::activity_swatch(
                        a.color.parse().unwrap_or(Color::WHITE)
                    ))
                    .width(16),
                    column![
                        with_icon(a.profile.icon.as_deref(), title, 14),
                        text(self.reminder_summary(a.profile.alerts.as_ref()))
                            .size(11)
                            .style(text::secondary)
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    settings::small_button("Edit", Message::Activity(Some(a.id.clone())))
                        .style(crate::view::action_style),
                    settings::small_button(
                        if archived { "Restore" } else { "Archive" },
                        Message::Library(a.id.clone(), false)
                    )
                    .style(crate::view::action_style),
                    settings::small_button("Delete", Message::Remove(a.id.clone()))
                        .style(crate::view::action_style)
                ]
                .align_y(Alignment::Center)
                .spacing(3)
                .padding([6, 6]),
            ));
        }
        c.push(rows.spacing(3))
    }
    pub fn activity_editor<'a>(&'a self, e: &'a Editor) -> iced::widget::Column<'a, Message> {
        column![
            title_field(e),
            settings::heading("Default description").size(13),
            e.description_input("Default description"),
            crate::text_menu::input(
                text_input("Default duration in minutes", &e.duration)
                    .padding([8, 8])
                    .on_input(|s| Message::Field(Field::Duration(s)))
            ),
            color::palette(e),
            self.alert_options(e)
        ]
        .spacing(8)
    }
    pub fn quick_reactions<'a>(
        &self,
        b: Option<&Block>,
        marked: Option<usize>,
    ) -> iced::widget::Row<'a, Message> {
        let current = b.and_then(|b| b.profile.reaction.as_deref());
        let mut quick = row![].spacing(1).align_y(Alignment::Center);
        for (i, s) in self
            .session
            .data
            .schedule
            .ranked_reactions()
            .into_iter()
            .enumerate()
        {
            let item = emoji(s, current);
            quick = quick.push(crate::view::hint(
                if Some(i) == marked {
                    item.style(crate::style::selected)
                } else {
                    item
                },
                activity_icon::name(s),
            ));
        }
        let more = crate::view::glyph('\u{E710}', Message::Panel(Panel::Emoji));
        quick.push(crate::view::hint(
            if marked == Some(6) {
                more.style(crate::style::selected)
            } else {
                more
            },
            "More emoji",
        ))
    }
    pub fn emoji_panel<'a>(
        &'a self,
        e: &'a Editor,
        b: Option<&Block>,
    ) -> iced::widget::Column<'a, Message> {
        activity_icon::picker(
            e,
            b.and_then(|b| b.profile.reaction.as_deref()),
            self.session.data.schedule.recent_reactions(),
        )
    }
}
fn emoji<'a>(s: &str, current: Option<&str>) -> iced::widget::Button<'a, Message> {
    let b = button(container(activity_icon::button_icon(s, 17)).center(32))
        .padding(0)
        .on_press(Message::React(s.to_owned()));
    if current == Some(s) {
        b.style(crate::style::selected)
    } else {
        b.style(crate::view::action_style)
    }
}
pub fn title_field(e: &Editor) -> Element<'_, Message> {
    let input = text_input(
        if e.panel == Panel::Activity {
            "Activity"
        } else {
            "Title or saved activity"
        },
        &e.name,
    )
    .id("activity")
    .size(if e.panel == Panel::Create { 13 } else { 14 })
    .padding([6, 7])
    .on_input(Message::Name);
    let input = if e.panel == Panel::Activity {
        input
    } else {
        input.on_submit(Message::ConfirmChoice)
    };
    let input = crate::text_menu::input(input);
    if e.panel == Panel::Create {
        return input;
    }
    let icon = match e.icon.as_deref() {
        Some(value) => activity_icon::button_icon(value, 20),
        None => crate::view::symbol('\u{E710}').into(),
    };
    let trigger = button(container(icon).center(32))
        .padding(0)
        .style(crate::view::action_style)
        .on_press(Message::Field(Field::ToggleIcons));
    row![crate::view::hint(trigger, "Activity icon"), input]
        .align_y(Alignment::Center)
        .spacing(6)
        .into()
}
