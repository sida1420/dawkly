use super::{
    forms::{command, menu_item, MENU_HEIGHT, MENU_LINE, MENU_PAD},
    settings::{self, hidden, ACTIONS},
    App, Editor, Message, MoreTarget, Panel,
};
use crate::files::FileAction;
use iced::{
    widget::{column, container, row, text},
    Color, Element, Length,
};

pub(crate) type DescriptionLink<'a> = (std::ops::Range<usize>, url::Url, &'a str);
pub(crate) type FormattedLinks<'a> = (String, Vec<DescriptionLink<'a>>);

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

fn link_placeholder(url: &url::Url) -> &'static str {
    if url.scheme() == "file" {
        "<file>...<file>"
    } else {
        "<web>...<web>"
    }
}

pub(crate) fn format_description_links(desc: &str, compact: bool) -> FormattedLinks<'_> {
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

fn plain_linked_text<'a>(
    desc: &'a str,
    links: Vec<(usize, (std::ops::Range<usize>, url::Url))>,
    focus: Option<usize>,
    accent: Color,
    size: u32,
    line: iced::widget::text::LineHeight,
) -> Element<'a, Message> {
    use iced::widget::{rich_text, span};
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
    rich_text(spans)
        .size(size)
        .line_height(line)
        .wrapping(iced::widget::text::Wrapping::WordOrGlyph)
        .on_link_click(Message::Link)
        .into()
}

fn compact_linked_text<'a>(
    desc: &'a str,
    links: Vec<(usize, (std::ops::Range<usize>, url::Url))>,
    focus: Option<usize>,
    accent: Color,
    size: u32,
    line: iced::widget::text::LineHeight,
) -> Element<'a, Message> {
    use iced::widget::{rich_text, span};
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
            rows.push(
                plain_text(if raw_line.is_empty() { " " } else { raw_line }, size, line).into(),
            );
        } else {
            if cursor < line_end {
                push_plain(&desc[cursor..line_end], &mut row_items);
            }
            rows.push(iced::widget::Row::with_children(row_items).wrap().into());
        }
        line_start = line_end + 1;
    }
    iced::widget::Column::with_children(rows).into()
}

pub(crate) fn linked_text<'a>(
    desc: &'a str,
    focus: Option<usize>,
    accent: Color,
    size: u32,
    line: iced::widget::text::LineHeight,
    compact_links: bool,
) -> Option<Element<'a, Message>> {
    let links: Vec<_> = crate::platform::links::ranges(desc).enumerate().collect();
    if links.is_empty() {
        return None;
    }
    Some(if compact_links {
        compact_linked_text(desc, links, focus, accent, size, line)
    } else {
        plain_linked_text(desc, links, focus, accent, size, line)
    })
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

const SHORTCUTS: [(&str, &str); 53] = [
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
];

const EXTRA_SHORTCUTS: [(&str, &str); 3] = [
    ("R / M / D", "Repeat, move, duplicate"),
    ("L / Ctrl+click", "Open first link"),
    ("G / ← / →", "Choose reaction"),
];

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

    pub(super) fn menu_buttons<'a>(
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

    pub(super) fn menu_panel<'a>(
        &'a self,
        e: &'a Editor,
    ) -> (&'static str, iced::widget::Column<'a, Message>) {
        let mut body = column![].spacing(6);
        let title = match e.panel {
            Panel::Edit => {
                body = body.spacing(0).extend(self.menu_buttons(e, e.panel));
                "Edit"
            }
            Panel::Help => {
                let all: Vec<_> = SHORTCUTS
                    .iter()
                    .chain(EXTRA_SHORTCUTS.iter())
                    .copied()
                    .chain(std::iter::once((
                        "Space / Enter",
                        "Apply or remove reaction",
                    )))
                    .collect();
                // Two columns when space permits, one scrollable list in small windows.
                let mut groups = row![].width(Length::Fill).spacing(20);
                for chunk in all.chunks(all.len().div_ceil(2)) {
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
            Panel::Slot => {
                body = body.extend(self.menu_buttons(e, e.panel));
                "Time slot"
            }
            Panel::Menu | Panel::MenuDescription | Panel::More => {
                let data = &self.session.data;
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
                    body = body
                        .push(iced::widget::rule::horizontal(1))
                        .push(self.quick_reactions(
                            self.grid.first_selected(),
                            e.marked.filter(|_| e.panel != Panel::More),
                        ));
                }
                "Block actions"
            }
            _ => unreachable!(),
        };
        (title, body)
    }
}
