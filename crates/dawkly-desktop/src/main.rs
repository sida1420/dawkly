#![windows_subsystem = "windows"]
mod grid;
mod platform;
use chrono::{Datelike, Duration, Local, Timelike};
use grid::{clock, fixture, Grid};
use iced::futures::channel::mpsc;
use iced::{
    keyboard,
    widget::{button, canvas, column, container, row, space, stack, text, text_editor},
    window, Alignment, Color, Element, Font, Length, Padding, Point, Size, Subscription, Task,
    Theme,
};
use std::time::Instant;
use tray_icon::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};

fn main() -> iced::Result {
    iced::daemon(boot, App::update, App::view)
        .title(|_: &App, _| String::from("Dawkly · Iced preview"))
        .theme(|_: &App, _| Theme::Dark)
        .default_font(Font::with_name("Segoe UI"))
        .subscription(App::subscription)
        .run()
}

struct App {
    grid: Grid,
    main: Option<window::Id>,
    popup: Option<window::Id>,
    tray: Option<TrayIcon>,
    editor: Option<text_editor::Content>,
    last: Option<(usize, Instant)>,
    muted: bool,
}
#[derive(Debug, Clone)]
enum Message {
    Init,
    BeginEdit,
    Blur(window::Id),
    Open,
    Popup(Point),
    Close(window::Id),
    Quit,
    Mute,
    Reminder,
    Tick,
    Week(i32),
    Select(Option<usize>),
    Key(keyboard::Key, bool, bool),
    Edit(text_editor::Action),
    Finish(bool),
    Ignore,
}
fn now() -> i32 {
    let n = Local::now();
    (n.weekday().num_days_from_monday() * 1440 + n.hour() * 60 + n.minute()) as i32
}
fn boot() -> (App, Task<Message>) {
    (
        App {
            grid: Grid {
                data: fixture(),
                now: now(),
                week: if std::env::args().any(|s| s == "--dense") {
                    1
                } else {
                    0
                },
                selected: None,
            },
            main: None,
            popup: None,
            tray: None,
            editor: None,
            last: None,
            muted: false,
        },
        Task::done(Message::Init),
    )
}
fn tray_events() -> impl iced::futures::Stream<Item = Message> {
    let (tx, rx) = mpsc::unbounded();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button,
            button_state: MouseButtonState::Up,
            position,
            ..
        } = event
        {
            let _ = tx.unbounded_send(match button {
                MouseButton::Left => Message::Open,
                MouseButton::Right => {
                    Message::Popup(Point::new(position.x as f32, position.y as f32))
                }
                _ => return,
            });
        }
    }));
    rx
}
fn icon() -> Option<TrayIcon> {
    let image = tray_icon::Icon::from_rgba(include_bytes!("../icon.rgba").to_vec(), 32, 32).ok()?;
    TrayIconBuilder::new()
        .with_icon(image)
        .with_tooltip("Dawkly · Iced preview")
        .build()
        .ok()
}

impl App {
    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(tray_events),
            window::close_requests().map(Message::Close),
            iced::event::listen_with(|ev, _, id| match ev {
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    Some(Message::Key(key, modifiers.shift(), modifiers.control()))
                }
                iced::Event::Window(window::Event::Unfocused) => Some(Message::Blur(id)),
                _ => None,
            }),
        ];
        if self.main.is_some() || self.popup.is_some() {
            subs.push(iced::time::every(std::time::Duration::from_secs(30)).map(|_| Message::Tick));
        }
        Subscription::batch(subs)
    }
    fn dismiss(&mut self) -> Task<Message> {
        self.popup.take().map(window::close).unwrap_or_default()
    }
    fn save(&mut self) {
        if let (Some(edit), Some(i)) = (self.editor.take(), self.grid.selected) {
            self.grid.data.cards[i].note = edit.text().trim_end().to_owned();
        }
    }
    fn edit(&mut self) -> Task<Message> {
        if let Some(i) = self.grid.selected {
            self.editor = Some(text_editor::Content::with_text(
                &self.grid.data.cards[i].note,
            ));
            return iced::widget::operation::focus("note");
        }
        Task::none()
    }
    fn update(&mut self, msg: Message) -> Task<Message> {
        use keyboard::key::Named;
        use keyboard::Key::Named as K;
        match msg {
            Message::BeginEdit => {
                if self.editor.is_none() {
                    return self.edit();
                }
            }
            Message::Init => {
                if !std::env::args().any(|s| s == "--no-tray") {
                    self.tray = icon();
                }
                if std::env::args().any(|s| s == "--test-reminder") {
                    let alarm = Task::perform(
                        async {
                            tokio::time::sleep(std::time::Duration::from_secs(12)).await;
                        },
                        |_| Message::Reminder,
                    );
                    return Task::batch([alarm, self.update(Message::Open)]);
                }
                return self.update(Message::Open);
            }
            Message::Open => {
                self.grid.now = now();
                let close = self.dismiss();
                if let Some(id) = self.main {
                    return close
                        .chain(window::minimize(id, false))
                        .chain(window::gain_focus(id));
                }
                let (id, open) = window::open(window::Settings {
                    position: window::Position::Centered,
                    size: Size::new(1150., 760.),
                    icon: window::icon::from_rgba(include_bytes!("../icon.rgba").to_vec(), 32, 32)
                        .ok(),
                    min_size: Some(Size::new(640., 460.)),
                    exit_on_close_request: false,
                    ..Default::default()
                });
                self.main = Some(id);
                return close.chain(open.map(|_| Message::Ignore));
            }
            Message::Popup(p) => {
                if self.popup.is_some() {
                    return self.dismiss();
                }
                self.grid.now = now();
                let (id, open) = window::open(window::Settings {
                    position: window::Position::Specific(platform::popup_position(p)),
                    size: Size::new(230., 210.),
                    decorations: false,
                    resizable: false,
                    level: window::Level::AlwaysOnTop,
                    exit_on_close_request: false,
                    ..Default::default()
                });
                self.popup = Some(id);
                return open.then(window::gain_focus);
            }
            Message::Reminder => {
                if !self.muted {
                    let outcome =
                        tauri_winrt_notification::Toast::new("com.dawly.timetable.IcedPreview")
                            .title("Dawkly · Iced preview")
                            .text1("Test reminder")
                            .sound(None)
                            .show();
                    if let Some(log) = std::env::var_os("DAWKLY_PREVIEW_LOG") {
                        let _ = std::fs::write(
                            log,
                            format!(
                                "Test toast API {outcome:?}, window open {}",
                                self.main.is_some()
                            ),
                        );
                    }
                }
            }
            Message::Quit => return iced::exit(),
            Message::Mute => self.muted = !self.muted,
            Message::Close(id) if self.main == Some(id) => {
                self.save();
                if platform::shift_down() || self.tray.is_none() {
                    return iced::exit();
                }
                if self.tray.as_ref().and_then(|t| t.rect()).is_none() {
                    return window::minimize(id, true);
                }
                self.main = None;
                return window::close(id);
            }
            Message::Blur(id) | Message::Close(id) if self.popup == Some(id) => {
                return self.dismiss()
            }
            Message::Tick => self.grid.now = now(),
            Message::Week(step) => {
                self.save();
                self.grid.week = if step == 0 { 0 } else { self.grid.week + step };
                self.grid.selected = None;
                self.last = None;
            }
            Message::Select(hit) => {
                self.save();
                self.grid.selected = hit;
                if let Some(i) = hit {
                    if self
                        .last
                        .take()
                        .is_some_and(|(j, t)| i == j && t.elapsed().as_millis() < 480)
                    {
                        return self.edit();
                    }
                    self.last = Some((i, Instant::now()));
                } else {
                    self.last = None;
                }
            }
            Message::Edit(action) => {
                if let Some(e) = &mut self.editor {
                    e.perform(action)
                }
            }
            Message::Key(key, shift, ctrl) => {
                if ctrl && shift && key.as_ref() == keyboard::Key::Character("q") {
                    return iced::exit();
                }
                if self.popup.is_some() {
                    if key == K(Named::Escape) {
                        return self.dismiss();
                    }
                    return Task::none();
                }
                if self.editor.is_some() {
                    match key {
                        K(Named::Escape) => self.editor = None,
                        K(Named::Enter) if ctrl => self.save(),
                        _ => {}
                    }
                } else {
                    match key {
                        K(Named::Tab) => self.grid.cycle(shift),
                        K(Named::ArrowUp) => self.grid.cycle(true),
                        K(Named::ArrowDown) => self.grid.cycle(false),
                        K(Named::ArrowRight) if ctrl => return self.update(Message::Week(1)),
                        K(Named::ArrowLeft) if ctrl => return self.update(Message::Week(-1)),
                        K(Named::Home) if ctrl => return self.update(Message::Week(0)),
                        K(Named::Enter) => return self.edit(),
                        K(Named::Escape) => self.grid.selected = None,
                        _ => {}
                    }
                }
            }
            Message::Finish(save) => {
                if save {
                    self.save()
                } else {
                    self.editor = None
                }
            }
            _ => {}
        }
        Task::none()
    }

    fn view(&self, id: window::Id) -> Element<'_, Message> {
        if Some(id) == self.popup {
            let mut content = column![].spacing(4);
            let t = self.grid.now;
            if let Some(c) = self
                .grid
                .data
                .cards
                .iter()
                .find(|c| c.start <= t && t < c.end)
            {
                content =
                    content.push(text(format!("{} · {} min left", c.title, c.end - t)).size(14));
            }
            if let Some(c) = self
                .grid
                .data
                .cards
                .iter()
                .filter(|c| c.start > t)
                .min_by_key(|c| c.start)
            {
                content =
                    content.push(text(format!("Next  {} · {}", c.title, clock(c.start))).size(13));
            }
            return container(
                content
                    .push(space().height(Length::Fill))
                    .push(action("Open timetable", Message::Open))
                    .push(action(
                        if self.muted {
                            "Resume notifications"
                        } else {
                            "Mute notifications"
                        },
                        Message::Mute,
                    ))
                    .push(action("Quit preview", Message::Quit)),
            )
            .padding(12)
            .into();
        }
        let mut bar = row![
            action("‹", Message::Week(-1)),
            action("›", Message::Week(1))
        ]
        .align_y(Alignment::Center);
        if self.grid.week != 0 {
            bar = bar.push(action("Today", Message::Week(0)))
        }
        bar = bar.push(space().width(Length::Fill));
        if let Some(i) = self.grid.selected.filter(|_| self.editor.is_none()) {
            let c = &self.grid.data.cards[i];
            bar = bar
                .push(
                    text(format!(
                        "{}   {} - {}",
                        c.title,
                        clock(c.start),
                        clock(c.end)
                    ))
                    .size(13),
                )
                .push(action("Edit note", Message::BeginEdit));
        }
        let today = Local::now().date_naive();
        let monday = today
            + Duration::days(
                (7 * self.grid.week) as i64 - today.weekday().num_days_from_monday() as i64,
            );
        let mut headers = row![space().width(grid::GUTTER)];
        for d in 0..7 {
            let day = monday + Duration::days(d);
            let label = day
                .format(if d == 0 || day.day() == 1 {
                    "%b %-d"
                } else {
                    "%-d"
                })
                .to_string();
            headers = headers.push(
                container(
                    column![
                        text(day.format("%a").to_string()).size(12),
                        text(label).size(14)
                    ]
                    .align_x(Alignment::Center),
                )
                .center_x(Length::FillPortion(1))
                .padding(4)
                .style(move |_| container::Style {
                    background: Some(Color::from_rgb8(32, 32, 32).into()),
                    text_color: Some(if today == day {
                        Color::from_rgb8(160, 190, 250)
                    } else {
                        Color::WHITE
                    }),
                    ..Default::default()
                }),
            );
        }
        let base = container(column![
            bar.height(40),
            headers,
            canvas(&self.grid).width(Length::Fill).height(Length::Fill)
        ])
        .padding(Padding {
            bottom: 10.,
            left: 12.,
            right: 12.,
            top: 0.,
        })
        .style(|_| container::Style {
            background: Some(Color::from_rgb8(20, 20, 20).into()),
            ..Default::default()
        });
        if let (Some(edit), Some(i)) = (&self.editor, self.grid.selected) {
            let panel = container(
                column![
                    row![
                        text(&self.grid.data.cards[i].title).size(15),
                        space().width(Length::Fill),
                        action("Done", Message::Finish(true))
                    ]
                    .align_y(Alignment::Center),
                    text_editor(edit)
                        .id("note")
                        .on_action(Message::Edit)
                        .height(120)
                        .size(15)
                ]
                .spacing(6),
            )
            .width(320)
            .padding(12)
            .style(container::rounded_box);
            stack![base, container(panel).center(Length::Fill)].into()
        } else {
            base.into()
        }
    }
}
fn action(label: &str, message: Message) -> iced::widget::Button<'_, Message> {
    button(text(label).size(if label.chars().count() == 1 { 22 } else { 14 }))
        .style(button::text)
        .on_press(message)
}
