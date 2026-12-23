use iced::widget::canvas::{Frame, Text};
use iced::{font, Color, Font, Pixels, Point, Rectangle, Size};

// Canvas text defaults to word-only wrapping. Materialize the visible lines
// from the same paragraph engine so URLs and long words wrap too.
pub(in crate::timetable) fn paragraph(
    content: &str,
    bounds: Size,
    size: f32,
    line_height: iced_core::text::LineHeight,
    bold: bool,
) -> iced_graphics::text::Paragraph {
    use iced_core::text::{Paragraph as _, Wrapping};
    iced_graphics::text::Paragraph::with_text(iced_core::text::Text {
        content,
        bounds,
        size: Pixels(size),
        line_height,
        font: Font {
            weight: if bold {
                font::Weight::Bold
            } else {
                font::Weight::Normal
            },
            ..Font::with_name("Segoe UI")
        },
        align_x: Default::default(),
        align_y: iced::alignment::Vertical::Top,
        shaping: iced_core::text::Shaping::Advanced,
        wrapping: Wrapping::WordOrGlyph,
    })
}

fn description_lines<'a>(
    content: &str,
    links: impl Iterator<Item = (std::ops::Range<usize>, url::Url, &'a str)>,
    width: f32,
    height: f32,
    mut hit: impl FnMut(Rectangle, &url::Url, &str),
) -> String {
    let paragraph = paragraph(
        content,
        Size::new(width, height),
        11.,
        iced_core::text::LineHeight::Absolute(Pixels(14.)),
        false,
    );
    let mut links = links.peekable();
    let mut starts = content.match_indices('\n').map(|(i, _)| i + 1);
    let mut offset = 0;
    let mut line = 0;
    let mut result = String::new();
    for (index, run) in paragraph.buffer().layout_runs().enumerate() {
        if run.line_top + 13. > height {
            break;
        }
        if index > 0 {
            result.push('\n');
        }
        let start = run.glyphs.iter().map(|g| g.start).min().unwrap_or(0);
        let end = run.glyphs.iter().map(|g| g.end).max().unwrap_or(0);
        result.push_str(&run.text[start..end]);
        // Keep the underline and click area on the same wrapped glyphs.
        while line < run.line_i {
            offset = starts.next().unwrap_or(content.len());
            line += 1;
        }
        // Both streams are ordered. A wrapped link stays current until its last row.
        while let Some((range, url, raw)) = links.peek() {
            if range.start >= offset + end {
                break;
            }
            if range.end <= offset + start {
                links.next();
                continue;
            }
            let mut x = width;
            let mut right = 0_f32;
            for glyph in run.glyphs {
                if range.contains(&(offset + glyph.start)) {
                    x = x.min(glyph.x);
                    right = right.max(glyph.x + glyph.w);
                }
            }
            if right > x {
                hit(
                    Rectangle::new(
                        Point::new(x, run.line_top),
                        Size::new(right.min(width) - x, 13.),
                    ),
                    url,
                    raw,
                );
            }
            if range.end > offset + end {
                break;
            }
            links.next();
        }
    }
    result
}

pub(super) struct DescriptionArgs<'a> {
    pub(super) r: Rectangle,
    pub(super) card: usize,
    pub(super) y: f32,
    pub(super) description_end: f32,
    pub(super) display_desc: &'a str,
    pub(super) mapped_links: Vec<(std::ops::Range<usize>, url::Url, &'a str)>,
    pub(super) ink: Color,
    pub(super) pixel: f32,
    pub(super) ghost: bool,
}

pub(super) fn paint_description(
    f: &mut Frame,
    args: DescriptionArgs<'_>,
    mut links: Option<&mut Vec<crate::timetable::HoveredLink>>,
) {
    let DescriptionArgs {
        r,
        card,
        y,
        description_end,
        display_desc,
        mapped_links,
        ink,
        pixel,
        ghost,
    } = args;
    if display_desc.is_empty() {
        return;
    }
    let width = r.width - 12.;
    if width <= 0. {
        return;
    }
    let description = Text {
        content: description_lines(
            display_desc,
            mapped_links.into_iter(),
            width,
            description_end - y,
            |mut area, url, raw| {
                area.x += r.x + 7.;
                area.y += r.y + y;
                f.fill_rectangle(
                    Point::new(area.x, area.y + 12.),
                    Size::new(area.width, pixel),
                    ink.scale_alpha(0.84),
                );
                if !ghost {
                    if let Some(links) = links.as_deref_mut() {
                        links.push(crate::timetable::HoveredLink {
                            card,
                            url: url.clone(),
                            raw: raw.to_owned(),
                            area,
                        });
                    }
                }
            },
        ),
        position: Point::new(r.x + 7., r.y + y),
        size: Pixels(11.),
        line_height: iced::widget::text::LineHeight::Absolute(Pixels(14.)),
        font: Font::with_name("Segoe UI"),
        shaping: iced::widget::text::Shaping::Advanced,
        color: ink.scale_alpha(0.84),
        ..Text::default()
    };
    let bottom = r.y + description_end;
    description.draw_with(|path, color| {
        if path
            .raw()
            .iter()
            .all(|event| event.to().y <= bottom && event.to().x <= r.x + r.width - 2.)
        {
            f.fill(&path, color);
        }
    });
}

#[test]
fn wrapped_link_hits_follow_the_visible_rows() {
    let content = "📚\n\nexample.com/long/path/that/wraps\nnext.org";
    let mut hits = Vec::new();
    description_lines(
        content,
        crate::platform::links::ranges(content).map(|(r, u)| (r, u, "")),
        76.,
        300.,
        |area, url, _| {
            hits.push((area.y, url.host_str().unwrap().to_owned()));
        },
    );
    assert!(hits.len() >= 3);
    assert!(hits.windows(2).all(|pair| pair[0].0 < pair[1].0));
    assert_eq!(hits.pop().unwrap().1, "next.org");
    assert!(hits.iter().all(|(_, host)| host == "example.com"));
}

#[test]
fn long_description_wraps_inside_the_available_rows() {
    let word = "e".repeat(70);
    let lines = description_lines(&word, std::iter::empty(), 80., 140., |_, _, _| {});
    assert!(lines.lines().count() > 1);
    assert_eq!(lines.replace('\n', ""), word);
    assert_eq!(
        description_lines(&word, std::iter::empty(), 80., 28., |_, _, _| {})
            .lines()
            .count(),
        2
    );
    assert_eq!(
        description_lines("one\ntwo", std::iter::empty(), 80., 28., |_, _, _| {}),
        "one\ntwo"
    );
}
