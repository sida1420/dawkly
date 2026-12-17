//! Only an active drag at the viewport edge schedules another frame.
use super::*;
use iced::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Edges {
    pub origin: Option<(i64, f64)>,
    pub sources: Vec<(usize, Block)>,
    zone: i32,
    turn: Option<Instant>,
    pan: Option<Instant>,
    changed: bool,
}

fn zone(at: f32, length: f32) -> i32 {
    if at < 20. {
        -1
    } else if at >= length - 20. {
        1
    } else {
        0
    }
}
pub(super) fn at_edge(p: Point, size: Size, gutter: f32) -> bool {
    zone(p.x - gutter, size.width - gutter) != 0 || zone(p.y, size.height) != 0
}
impl Grid {
    pub(super) fn watch_edges(
        &self,
        d: &mut Drag,
        size: Size,
        now: Instant,
        mods: keyboard::Modifiers,
    ) -> Option<canvas::Action<Message>> {
        use canvas::Action;
        if d.generation != self.generation || d.week != self.week || d.mode == Mode::Select {
            return None;
        }
        if std::mem::take(&mut d.edges.changed) && d.hit.is_some() {
            return Some(Action::publish(Message::Drag(
                self.live_plan(d, size, mods),
            )));
        }
        let p = d.current;
        if !Rectangle::new(
            Point::new(self.gutter(), 0.),
            Size::new(size.width - self.gutter(), size.height),
        )
        .contains(p)
            || (p.distance(d.origin) <= 3. && d.edges.origin.is_none())
        {
            d.edges.turn = None;
            d.edges.pan = None;
            d.edges.zone = 0;
            return None;
        }
        let side = if d.mode == Mode::Move {
            zone(p.x - self.gutter(), size.width - self.gutter())
        } else {
            0
        };
        if d.edges.zone != side {
            d.edges.zone = side;
            d.edges.turn = (side != 0).then_some(now + Duration::from_millis(500));
        }
        if d.edges.turn.is_some_and(|at| now >= at) {
            if d.edges.sources.is_empty() {
                let i = d.hit?;
                d.edges
                    .origin
                    .get_or_insert_with(|| self.point_time(d.origin, size));
                d.edges.sources = self
                    .targets(i)
                    .into_iter()
                    .map(|j| (j, self.blocks[j].clone()))
                    .collect();
            }
            d.edges.turn = None;
            d.edges.changed = true;
            d.week += i64::from(side) * WEEK;
            d.generation += 1;
            return Some(Action::publish(Message::DragWeek(d.week)));
        }
        let vertical = if !mods.shift() {
            zone(p.y, size.height)
        } else {
            0
        };
        let view = self.viewport.scroll(vertical as f32 * 5. / size.height);
        if vertical == 0 || view == self.viewport {
            d.edges.pan = None
        } else if d.edges.pan.is_none_or(|at| now >= at) {
            d.edges
                .origin
                .get_or_insert_with(|| self.point_time(d.origin, size));
            d.vertical = vertical.cmp(&0);
            d.edges.pan = Some(now + Duration::from_millis(16));
            d.edges.changed = true;
            return Some(Action::publish(Message::View(view)));
        }
        d.edges
            .turn
            .into_iter()
            .chain(d.edges.pan)
            .min()
            .map(Action::request_redraw_at)
    }
}
