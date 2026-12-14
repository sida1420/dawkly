use super::Message;
use iced::widget::canvas::{self, Frame, Geometry, Path, Text};
use iced::{font, mouse, Color, Font, Pixels, Point, Rectangle, Renderer, Size, Theme};
use serde::Deserialize;

#[derive(Deserialize)]
pub struct Fixture {
    pub cards: Vec<Card>,
    placements: Vec<Placement>,
}
#[derive(Deserialize)]
pub struct Card {
    id: String,
    pub title: String,
    color: String,
    pub start: i32,
    pub end: i32,
    #[serde(default)]
    pub note: String,
}
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Placement {
    id: String,
    day: i32,
    width: f32,
    start_inset: f32,
    end_inset: f32,
    order: i32,
}
pub fn fixture() -> Fixture {
    serde_json::from_str(include_str!("../fixture.json")).unwrap()
}
pub fn clock(m: i32) -> String {
    let t = m.rem_euclid(1440);
    format!("{:02}:{:02}", t / 60, t % 60)
}
pub const GUTTER: f32 = 55.;
pub struct Grid {
    pub data: Fixture,
    pub week: i32,
    pub selected: Option<usize>,
    pub now: i32,
}
impl Grid {
    fn boxes(&self, size: Size) -> Vec<(usize, Rectangle)> {
        let w = (size.width - GUTTER) / 7.;
        let track = w - 6.;
        let sample = [84f32, 140., 200.]
            .into_iter()
            .min_by(|a, b| (a - track).abs().total_cmp(&(b - track).abs()))
            .unwrap();
        let mut visible: Vec<_> = self
            .data
            .placements
            .iter()
            .filter(|p| p.width == sample && (0..7).contains(&(p.day - self.week * 7)))
            .collect();
        visible.sort_by_key(|p| p.order);
        visible
            .into_iter()
            .map(|p| {
                let i = self.data.cards.iter().position(|c| c.id == p.id).unwrap();
                let c = &self.data.cards[i];
                let y = |m: i32| (m - p.day * 1440).clamp(0, 1440) as f32 * size.height / 1440.;
                (
                    i,
                    Rectangle {
                        x: GUTTER + w * (p.day - self.week * 7) as f32 + track * p.start_inset,
                        y: y(c.start),
                        width: track * (1. - p.end_inset - p.start_inset),
                        height: y(c.end) - y(c.start),
                    },
                )
            })
            .collect()
    }
    pub fn cycle(&mut self, back: bool) {
        let mut indices: Vec<_> = self
            .data
            .cards
            .iter()
            .enumerate()
            .filter(|(_, c)| c.start < (self.week + 1) * 10080 && c.end > self.week * 10080)
            .map(|(i, _)| i)
            .collect();
        indices.sort_by_key(|&i| self.data.cards[i].start);
        if back {
            indices.reverse()
        }
        self.selected = indices
            .iter()
            .position(|i| Some(*i) == self.selected)
            .and_then(|i| indices.get(i + 1))
            .or(indices.first())
            .copied();
    }
}
fn label(
    f: &mut Frame,
    content: String,
    x: f32,
    y: f32,
    size: f32,
    bold: bool,
    color: Color,
    edge: Option<f32>,
) {
    let text = Text {
        content,
        position: Point::new(x, y),
        color,
        size: Pixels(size),
        font: Font {
            weight: if bold {
                font::Weight::Bold
            } else {
                font::Weight::Normal
            },
            ..Font::with_name("Segoe UI")
        },
        shaping: iced::widget::text::Shaping::Advanced,
        ..Text::default()
    };
    if let Some(right) = edge {
        text.draw_with(|path, color| {
            if path.raw().iter().all(|event| event.to().x <= right) {
                f.fill(&path, color);
            }
        });
    } else {
        f.fill_text(text);
    }
}
impl canvas::Program<Message> for Grid {
    type State = ();
    fn update(
        &self,
        _: &mut (),
        event: &canvas::Event,
        b: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<Message>> {
        if let canvas::Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) = event {
            let point = cursor.position_in(b)?;
            let hit = self
                .boxes(b.size())
                .into_iter()
                .rev()
                .find(|(_, r)| r.contains(point))
                .map(|(i, _)| i);
            return Some(canvas::Action::publish(Message::Select(hit)).and_capture());
        }
        None
    }
    fn draw(
        &self,
        _: &(),
        renderer: &Renderer,
        _: &Theme,
        b: Rectangle,
        _: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut f = Frame::new(renderer, b.size());
        let w = (b.width - GUTTER) / 7.;
        let hour = b.height / 24.;
        let line = Color::from_rgb8(51, 51, 51);
        f.fill_rectangle(Point::ORIGIN, b.size(), Color::from_rgb8(27, 27, 27));
        for d in 0..=7 {
            f.fill_rectangle(
                Point::new((GUTTER + d as f32 * w).round() - 1., 0.),
                Size::new(1., b.height),
                line,
            );
        }
        for h in (0..=24).step_by(if hour >= 28. { 1 } else { 2 }) {
            let y = (hour * h as f32).round().min(b.height - 1.);
            f.fill_rectangle(Point::new(GUTTER, y), Size::new(b.width - GUTTER, 1.), line);
            label(
                &mut f,
                format!("{h:02}:00"),
                13.,
                (y - 5.).clamp(0., b.height - 14.),
                11.,
                false,
                Color::from_rgb8(205, 205, 205),
                None,
            );
        }
        for (i, r) in self.boxes(b.size()) {
            let c = &self.data.cards[i];
            let accent = c.color.parse::<Color>().unwrap();
            let body = Color::from_rgb(
                0.068 + accent.r * 0.24,
                0.068 + accent.g * 0.24,
                0.068 + accent.b * 0.24,
            );
            let rect =
                Path::rounded_rectangle(r.position(), r.size(), (r.height / 3.).min(5.).into());
            f.fill(&rect, body);
            f.fill_rectangle(
                Point::new(r.x, r.y + 1.),
                Size::new(3., (r.height - 2.).max(1.)),
                accent,
            );
            if self.selected == Some(i) {
                f.stroke(
                    &rect,
                    canvas::Stroke::default()
                        .with_color(Color::WHITE)
                        .with_width(1.),
                );
            }
            if r.height >= 12. {
                {
                    let frame = &mut f;
                    let right = Some(r.x + r.width - 2.);
                    let pad = ((r.height - 15.) / 2.).clamp(0., 3.);
                    label(
                        frame,
                        c.title.clone(),
                        r.x + 7.,
                        r.y + pad,
                        12.,
                        true,
                        Color::WHITE,
                        right,
                    );
                    if r.height >= 29. {
                        label(
                            frame,
                            format!("{} - {}", clock(c.start), clock(c.end)),
                            r.x + 7.,
                            r.y + pad + 14.,
                            10.,
                            false,
                            Color::WHITE,
                            right,
                        );
                    }
                    if !c.note.is_empty() {
                        frame.fill(
                            &Path::circle(Point::new(r.x + r.width - 8., r.y + 8.), 4.),
                            Color::WHITE,
                        );
                    }
                }
            }
        }
        if self.week == 0 {
            let x = GUTTER + w * (self.now / 1440) as f32;
            let y = hour * (self.now % 1440) as f32 / 60.;
            let blue = Color::from_rgb8(160, 190, 250);
            f.fill_rectangle(Point::new(x, y), Size::new(w, 1.), blue);
            f.fill(&Path::circle(Point::new(x + 3., y), 3.), blue);
        }
        vec![f.into_geometry()]
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixture_weeks() {
        let mut grid = Grid {
            data: fixture(),
            week: 1,
            selected: None,
            now: 0,
        };
        assert_eq!(grid.data.cards.len(), 75);
        for width in [616., 696., 1416.] {
            let boxes = grid.boxes(Size::new(width, 440.));
            assert_eq!(boxes.len(), 37);
            for (_, r) in boxes {
                assert!(r.width > 0. && r.height > 0. && r.x >= GUTTER && r.x + r.width <= width);
            }
        }
        grid.cycle(false);
        grid.cycle(true);
        assert_eq!(
            grid.data.cards[grid.selected.unwrap()].title,
            "Weekly review"
        );
        grid.week = 2;
        grid.cycle(false);
        assert_eq!(grid.selected, None);
    }
}
