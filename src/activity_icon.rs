//! Shared emoji catalogue. Activity choices edit the draft, reactions edit the block.
use crate::{
    editor::{emoji_view, Editor, Field},
    Message,
};
use iced::{
    widget::{button, column, row, space, text_input},
    Alignment, Element, Length,
};

pub fn view<'a>(key: &str, size: u32) -> Element<'a, Message> {
    emoji_view(key, size)
}

// Segoe UI Emoji text fallback sits above its line box's centre; DirectWrite bitmaps are centered.
pub fn button_icon<'a>(key: &str, size: u32) -> Element<'a, Message> {
    let inset = if crate::platform::emoji::render(key, size).is_none()
        && crate::editor::emoji_font(key) == iced::Font::with_name("Segoe UI Emoji")
    {
        size as f32 * 0.24
    } else {
        0.
    };
    iced::widget::container(view(key, size))
        .padding(iced::Padding::default().top(inset))
        .into()
}

const TABS: [(&str, &str); 9] = [
    ("🕓", ""),
    ("🙂", "people"),
    ("🐻", "nature"),
    ("🍎", "foods"),
    ("⚽", "activity"),
    ("🚗", "places"),
    ("💡", "objects"),
    ("❤️", "symbols"),
    ("🏁", "flags"),
];
const PAGE: usize = 32;
const CATALOGUE: &str = include_str!("../assets/emoji.tsv");
pub fn name(key: &str) -> &'static str {
    static NAMES: std::sync::LazyLock<std::collections::HashMap<&str, &str>> =
        std::sync::LazyLock::new(|| {
            CATALOGUE
                .lines()
                .filter_map(|line| {
                    let mut fields = line.split('\t');
                    Some((fields.next()?, fields.nth(1)?))
                })
                .collect()
        });
    NAMES.get(key).copied().unwrap_or("Emoji")
}
fn matches<'a>(query: &'a str, page: usize, category: usize, recent: Vec<&'a str>) -> Vec<&'a str> {
    use unicode_segmentation::UnicodeSegmentation;
    let mut pasted = Vec::new();
    for glyph in query
        .graphemes(true)
        .filter(|g| dawkly_core::workspace::valid_icon(g))
    {
        if !pasted.contains(&glyph) {
            pasted.push(glyph);
        }
    }
    if !pasted.is_empty() {
        return pasted
            .into_iter()
            .skip(page * PAGE)
            .take(PAGE + 1)
            .collect();
    }
    let q = query.trim().to_lowercase();
    let terms: Vec<_> = q.split_whitespace().collect();
    let recent = if q.is_empty() && category == 0 {
        recent
    } else {
        vec![]
    };
    let group = TABS[category.max(1)].1;
    let found = CATALOGUE.lines().filter_map(|line| {
        let (key, words) = line.split_once('\t')?;
        if q.is_empty() {
            (words.split_once('\t')?.0 == group && !recent.contains(&key)).then_some(key)
        } else {
            terms.iter().all(|s| line.contains(s)).then_some(key)
        }
    });
    recent
        .iter()
        .copied()
        .chain(found)
        .skip(page * PAGE)
        .take(PAGE + 1)
        .collect()
}
fn choose_msg(icon: bool, s: &str) -> Message {
    if icon {
        Message::Field(Field::Icon(s.to_owned()))
    } else {
        Message::React(s.to_owned())
    }
}

fn picker_search<'a>(
    icon: bool,
    query: &str,
    current: Option<&str>,
    first_match: Option<&str>,
) -> iced::widget::Row<'a, Message> {
    let submit = if dawkly_core::workspace::valid_icon(query.trim()) {
        Some(choose_msg(icon, query.trim()))
    } else {
        first_match.map(|key| choose_msg(icon, key))
    };
    let input = text_input("Search emoji", query)
        .size(13)
        .id(if icon { "icon-search" } else { "activity" })
        .on_input(move |s| {
            if icon {
                Message::Field(Field::IconQuery(s))
            } else {
                Message::Name(s)
            }
        })
        .on_submit_maybe(submit);
    let mut search = row![crate::text_menu::input(input)]
        .spacing(3)
        .align_y(Alignment::Center);
    if let Some(value) = current {
        search = search.push(crate::view::hint(
            crate::view::glyph('\u{E74D}', choose_msg(icon, if icon { "" } else { value })),
            if icon { "Remove icon" } else { "Remove emoji" },
        ));
    }
    search
}

fn picker_tabs<'a>(category: usize, empty_query: bool) -> iced::widget::Row<'a, Message> {
    let mut tabs = row![].width(Length::Fill);
    for (i, (glyph, _)) in TABS.iter().enumerate() {
        let tab = button(
            iced::widget::container(button_icon(glyph, 14))
                .center_x(Length::Fill)
                .center_y(27),
        )
        .padding(0)
        .on_press(Message::Field(Field::EmojiCategory(i)));
        tabs = tabs.push(crate::view::hint(
            if empty_query && i == category {
                tab.style(crate::style::selected)
            } else {
                tab.style(crate::view::action_style)
            },
            if i == 0 { "Recent" } else { TABS[i].1 },
        ));
    }
    tabs
}

fn picker_strip<'a>(
    group: &[&str],
    icon: bool,
    current: Option<&str>,
) -> iced::widget::Row<'a, Message> {
    let mut strip = row![].width(Length::Fill);
    for &key in group {
        let b = button(
            iced::widget::container(button_icon(key, 17))
                .center_x(Length::Fill)
                .center_y(30),
        )
        .padding(0)
        .on_press(if current == Some(key) && !icon {
            Message::Cancel
        } else {
            choose_msg(icon, key)
        });
        strip = strip.push(crate::view::hint(
            if current == Some(key) {
                b.style(crate::style::selected)
            } else {
                b.style(crate::view::action_style)
            },
            name(key),
        ));
    }
    if group.len() < 8 {
        strip = strip.push(space().width(Length::FillPortion((8 - group.len()) as u16)));
    }
    strip
}

fn picker_pagination<'a>(page: usize, has_next: bool) -> iced::widget::Row<'a, Message> {
    let arrow = |s: &'static str, delta, enabled: bool| {
        crate::view::hint(
            button(s)
                .padding([1, 8])
                .style(crate::view::action_style)
                .on_press_maybe(enabled.then_some(Message::Field(Field::EmojiPage(delta)))),
            if delta < 0 {
                "Previous page"
            } else {
                "Next page"
            },
        )
    };
    row![
        arrow("‹", -1, page > 0),
        space().width(Length::Fill),
        arrow("›", 1, has_next)
    ]
}

pub fn picker<'a>(
    e: &Editor,
    current: Option<&str>,
    recent: Vec<&str>,
) -> iced::widget::Column<'a, Message> {
    let icon = e.icons_open;
    let query = if icon { &e.icon_query } else { &e.name };
    let found = matches(query, e.emoji_page, e.emoji_category, recent);
    let search = picker_search(icon, query, current, found.first().copied());
    let tabs = picker_tabs(e.emoji_category, query.trim().is_empty());
    let divider = iced::widget::container(iced::widget::rule::horizontal(1)).padding([3, 0]);
    let mut c = column![search, tabs, divider].spacing(2);
    for group in found[..found.len().min(PAGE)].chunks(8) {
        c = c.push(picker_strip(group, icon, current));
    }
    if found.is_empty() {
        c = c.push(iced::widget::text("No matching emoji").size(13));
    }
    if e.emoji_page > 0 || found.len() > PAGE {
        c = c.push(picker_pagination(e.emoji_page, found.len() > PAGE));
    }
    c
}

#[cfg(test)]
#[test]
fn catalogue_can_be_saved_and_searched() {
    use dawkly_core::workspace::valid_icon;
    assert!(matches("vietnam", 0, 0, vec![]).contains(&"🇻🇳"));
    assert_eq!(matches("😂😂😂stsrn", 0, 0, vec![]), ["😂"]);
    assert_eq!(matches("🇻🇳👨‍👩‍👧‍👦", 0, 0, vec![]), ["🇻🇳", "👨‍👩‍👧‍👦"]);
    assert!(matches("rocket", 0, 0, vec![]).contains(&"🚀"));
    for key in CATALOGUE
        .lines()
        .filter_map(|line| line.split_once('\t').map(|(k, _)| k))
    {
        assert!(valid_icon(key), "{key}");
        assert_ne!(name(key), "Emoji");
    }
    assert!(!valid_icon("🚀🚀"));
    assert!(!valid_icon("word"));
    for category in 1..TABS.len() {
        assert!(!matches("", 0, category, vec![]).is_empty());
    }
}
