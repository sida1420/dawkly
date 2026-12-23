//! The mouse and keyboard use the same ordered set of tray actions.
use crate::{
    platform,
    view::{action_style, symbol},
    App, Message,
};
use dawkly_core::{calendar::DAY, workspace::Block};
use iced::{
    keyboard::{key::Named, Key},
    widget::{button, column, container, mouse_area, progress_bar, row, rule, space, text},
    Alignment, Color, Element, Length, Task,
};

#[derive(Default)]
struct Status<'a> {
    current: Option<&'a Block>,
    running: usize,
    next: Option<&'a Block>,
    together: usize,
}

fn status<'a>(events: impl Iterator<Item = &'a Block>, t: i64) -> Status<'a> {
    let mut s = Status::default();
    for b in events {
        if b.start <= t {
            if b.end <= t {
                continue;
            }
            s.running += 1;
            if s.current
                .is_none_or(|c| (b.start, b.end) < (c.start, c.end))
            {
                s.current = Some(b);
            }
        } else if s.next.is_none_or(|n| b.start < n.start) {
            s.next = Some(b);
            s.together = 1;
        } else if let Some(n) = s.next.filter(|n| n.start == b.start) {
            s.together += 1;
            if b.end > n.end || (b.end == n.end && b.id < n.id) {
                s.next = Some(b);
            }
        }
    }
    s
}

fn next_date(start: i64, t: i64) -> Option<String> {
    let day = start.div_euclid(DAY);
    match day - t.div_euclid(DAY) {
        0 => None,
        1 => Some("Tomorrow".into()),
        _ => chrono::DateTime::from_timestamp(day * 86400, 0)
            .map(|d| d.format("%a, %b %-d").to_string()),
    }
}

const MUTE: usize = 1;
impl App {
    fn tray_actions(&self, submenu: bool) -> [(&'static str, Message); 3] {
        if submenu {
            [
                ("1 hour", Message::Mute(60)),
                ("Until tomorrow", Message::MuteTomorrow),
                ("Until resumed", Message::Mute(-1)),
            ]
        } else {
            [
                ("Open timetable", Message::Open),
                if self.muted {
                    ("Resume notifications", Message::Mute(0))
                } else {
                    ("Mute notifications", Message::MuteMenu(true))
                },
                ("Quit", Message::Quit),
            ]
        }
    }
    pub(super) fn tray_key(&mut self, key: Key, shift: bool) -> Task<Message> {
        let Key::Named(key) = key else {
            return Task::none();
        };
        let actions = self.tray_actions(self.mute_menu);
        let len = actions.len();
        let index = self.tray_focus.unwrap_or(0);
        match key {
            Named::Escape | Named::ArrowLeft if self.mute_menu => {
                let task = self.update(Message::MuteMenu(false));
                self.tray_focus = Some(MUTE);
                return task;
            }
            Named::Escape => return self.dismiss(),
            Named::ArrowRight | Named::ArrowDown | Named::Enter | Named::Space
                if !self.mute_menu && index == MUTE && !self.muted =>
            {
                let task = self.update(Message::MuteMenu(true));
                self.tray_focus = Some(0);
                return task;
            }
            Named::Enter | Named::Space if self.tray_focus.is_some() => {
                return self.update(actions[index].1.clone())
            }
            Named::Tab | Named::ArrowUp | Named::ArrowDown | Named::Home | Named::End => {
                self.mute_hover = None;
                self.tray_focus = Some(match key {
                    Named::Home => 0,
                    Named::End => len - 1,
                    _ if key == Named::ArrowUp || (key == Named::Tab && shift) => {
                        self.tray_focus.map_or(len - 1, |i| (i + len - 1) % len)
                    }
                    _ => self.tray_focus.map_or(0, |i| (i + 1) % len),
                });
            }
            _ => {}
        }
        Task::none()
    }

    fn tray_row(
        &self,
        submenu: bool,
        index: usize,
        label: &'static str,
        action: Message,
    ) -> Element<'static, Message> {
        let toggle = !submenu && index == MUTE && !self.muted;
        let highlighted = (toggle && self.mute_menu)
            || (self.mute_menu == submenu && self.tray_focus == Some(index));
        let mut line = row![text(label).size(13).width(Length::Fill)].align_y(Alignment::Center);
        if toggle {
            line = line.push(symbol(if self.popup_anchor.1 {
                '\u{E76B}'
            } else {
                '\u{E76C}'
            }));
        }
        let item = button(container(line).center_y(f32::from(platform::tray::ACTION_HEIGHT)))
            .on_press(action)
            .width(Length::Fill)
            .padding([0, 6])
            .style(move |t, s| {
                action_style(
                    t,
                    if highlighted {
                        button::Status::Hovered
                    } else {
                        s
                    },
                )
            });
        if toggle {
            mouse_area(item)
                .on_enter(Message::MuteHover(true))
                .on_exit(Message::MuteHover(false))
                .into()
        } else {
            item.into()
        }
    }

    fn tray_error_banner(&self) -> Option<(String, f32)> {
        let err = self.error.as_deref()?;
        use iced_core::text::{Paragraph as _, Shaping, Text, Wrapping};
        use iced_graphics::text::Paragraph;
        use unicode_segmentation::UnicodeSegmentation;
        let width = platform::TRAY_WIDTH - 14.;
        let line_h = 14.;
        let measure = |s: &str| {
            Paragraph::with_text(Text {
                content: s,
                bounds: iced::Size::new(width, f32::INFINITY),
                size: iced::Pixels(11.),
                font: iced::Font::with_name("Segoe UI"),
                line_height: iced::widget::text::LineHeight::Absolute(iced::Pixels(line_h)),
                align_x: Default::default(),
                align_y: iced::alignment::Vertical::Top,
                shaping: Shaping::Advanced,
                wrapping: Wrapping::WordOrGlyph,
            })
            .min_bounds()
            .height
        };
        let single = measure(err);
        let (shown, text_h) = if single <= 2. * line_h + 1. {
            (err.to_owned(), single.max(line_h))
        } else {
            let cuts: Vec<_> = err.grapheme_indices(true).map(|(i, _)| i).collect();
            let n =
                cuts.partition_point(|&i| measure(&format!("{}…", &err[..i])) <= 2. * line_h + 1.);
            let clipped = format!("{}…", err[..cuts[n.saturating_sub(1)]].trim_end());
            let h = measure(&clipped).min(2. * line_h);
            (clipped, h.max(line_h))
        };
        Some((shown, text_h.ceil() + 6.))
    }

    pub(super) fn tray_height(&self) -> f32 {
        let t = self.grid.now;
        let schedule = &self.session.data.schedule;
        let generated = schedule.tray_repeats(t);
        let s = status(schedule.blocks.iter().chain(&generated), t);
        let mut height = f32::from(platform::tray::MENU_HEIGHT);
        if s.current.is_some() {
            height += 25.;
        }
        if let Some(b) = s.next {
            height += 18.;
            if b.start.div_euclid(DAY) != t.div_euclid(DAY) {
                height += 15.;
            }
        }
        if let Some((_, h)) = self.tray_error_banner() {
            height += h;
            if s.current.is_none() && s.next.is_none() {
                height += 2.;
            }
        }
        height
    }

    fn tray_block_name(&self, b: &Block, current: bool) -> Element<'static, Message> {
        let target = platform::links::first(b);
        let label = iced::widget::rich_text::<(), _, _, _>([iced::widget::span(
            self.grid.name(b).to_owned(),
        )
        .underline(target.is_some())])
        .size(if current { 14 } else { 12 })
        .width(Length::Fill)
        .wrapping(text::Wrapping::None);
        let label = if current {
            label.font(iced::Font {
                weight: iced::font::Weight::Bold,
                ..iced::Font::with_name("Segoe UI")
            })
        } else {
            label
        };
        if let Some(url) = target {
            mouse_area(label)
                .interaction(iced::mouse::Interaction::Pointer)
                .on_press(Message::TrayLink(url))
                .into()
        } else {
            label.into()
        }
    }

    fn push_tray_current<'a>(
        &self,
        col: iced::widget::Column<'a, Message>,
        b: &Block,
        running: usize,
        t: i64,
    ) -> iced::widget::Column<'a, Message> {
        let color = b.color.parse::<Color>().unwrap_or(Color::WHITE);
        let mut line = row![self.tray_block_name(b, true)]
            .spacing(5)
            .align_y(Alignment::Center);
        if running > 1 {
            line = line.push(
                text(format!("+{} running", running - 1))
                    .size(11)
                    .style(text::secondary),
            );
        }
        col.push(
            line.push(text(format!("Ends {}", self.grid.time(b.end.rem_euclid(DAY)))).size(12)),
        )
        .push(
            progress_bar(0.0..=(b.end - b.start) as f32, (t - b.start) as f32)
                .girth(4)
                .style(move |theme: &iced::Theme| progress_bar::Style {
                    background: theme.extended_palette().background.strong.color.into(),
                    bar: color.into(),
                    border: iced::border::rounded(4),
                }),
        )
    }

    fn push_tray_next<'a>(
        &self,
        col: iced::widget::Column<'a, Message>,
        b: &Block,
        together: usize,
        t: i64,
    ) -> iced::widget::Column<'a, Message> {
        let color = b
            .color
            .parse::<Color>()
            .unwrap_or(self.theme().palette().text);
        let mut line = row![
            text("Next").size(12),
            crate::editor::color::activity_swatch(color),
            self.tray_block_name(b, false)
        ]
        .spacing(5)
        .align_y(Alignment::Center);
        if together > 1 {
            line = line.push(
                text(format!("+{} more", together - 1))
                    .size(11)
                    .style(text::secondary),
            );
        }
        let clock = self.grid.time(b.start.rem_euclid(DAY));
        if let Some(date) = next_date(b.start, t) {
            col.push(line).push(container(
                text(format!("{date} · {clock}"))
                    .size(11)
                    .style(text::secondary),
            ))
        } else {
            col.push(line.push(text(clock).size(12)))
        }
    }

    fn tray_mute_flyout(&self, left: bool) -> Element<'static, Message> {
        let options = iced::widget::Column::with_children(
            self.tray_actions(true)
                .into_iter()
                .enumerate()
                .map(|(i, (label, msg))| self.tray_row(true, i, label, msg)),
        )
        .padding(4)
        .width(platform::MUTE_WIDTH + platform::tray::FLYOUT_OVERLAP);
        let panel = container(options)
            .height(f32::from(platform::tray::FLYOUT_HEIGHT))
            .style(crate::style::tray);
        let side = mouse_area(crate::style::shadowed(panel, platform::tray::RADIUS))
            .on_enter(Message::MuteHover(true))
            .on_exit(Message::MuteHover(false));
        let dock = container(side).align_bottom(Length::Fill);
        if left {
            dock.align_left(Length::Fill)
        } else {
            dock.align_right(Length::Fill)
        }
        .into()
    }

    pub(super) fn tray_view(&self) -> Element<'_, Message> {
        let mut c = column![].spacing(1);
        let t = self.grid.now;
        let schedule = &self.session.data.schedule;
        let generated = schedule.tray_repeats(t);
        let s = status(schedule.blocks.iter().chain(&generated), t);
        if let Some(b) = s.current {
            c = self.push_tray_current(c, b, s.running, t);
        }
        if let Some(b) = s.next {
            c = self.push_tray_next(c, b, s.together, t);
        }
        if let Some((err, _)) = self.tray_error_banner() {
            if s.current.is_some() || s.next.is_some() {
                c = c.push(rule::horizontal(1));
            }
            let danger = crate::style::colors(self.dark()).danger;
            c = c.push(
                container(
                    text(err)
                        .size(11)
                        .line_height(iced::widget::text::LineHeight::Absolute(iced::Pixels(14.)))
                        .color(danger)
                        .wrapping(text::Wrapping::WordOrGlyph),
                )
                .padding([2, 0]),
            );
        }
        c = c.push(space().height(Length::Fill));
        if s.current.is_some() || s.next.is_some() || self.error.is_some() {
            c = c.push(rule::horizontal(1));
        }
        for (i, (label, msg)) in self.tray_actions(false).into_iter().enumerate() {
            if i == 2 {
                c = c.push(rule::horizontal(1));
            }
            c = c.push(self.tray_row(false, i, label, msg));
        }
        let menu = container(c)
            .width(platform::TRAY_WIDTH)
            .style(crate::style::tray)
            .padding([5, 7]);
        // Keep the same parent widget when the pointer crosses the join.
        let left = self.popup_anchor.1;
        let x = if self.mute_menu && left {
            platform::MUTE_WIDTH
        } else {
            0.
        };
        let mut layers = iced::widget::stack![row![space().width(x), menu].width(Length::Fill)];
        if self.mute_menu {
            layers = layers.push(self.tray_mute_flyout(left));
        }
        layers.into()
    }
}

#[test]
fn status_counts_only_matching_starts_and_dates() {
    let events = [
        ("old", 10, 60),
        ("current", 20, 120),
        ("also", 50, 100),
        ("later", 200, 230),
        ("short", 130, 155),
        ("z", 130, 160),
        ("a", 130, 160),
    ]
    .map(|(id, start, end)| Block::titled(id.into(), id.into(), "#777777".into(), start, end));
    let s = status(events.iter(), 60);
    assert_eq!((s.running, s.together), (2, 3));
    assert_eq!(s.current.unwrap().id, "current");
    assert_eq!(s.next.unwrap().id, "a");
    assert_eq!(next_date(1439, 60), None);
    assert_eq!(next_date(DAY, 1439).as_deref(), Some("Tomorrow"));
    assert_eq!(next_date(2 * DAY, 60).as_deref(), Some("Sat, Jan 3"));
}
