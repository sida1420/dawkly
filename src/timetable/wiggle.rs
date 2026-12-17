use super::{Grid, DAY, WEEK};
use iced::{widget::canvas::Frame, Point, Size, Vector};
use std::time::{Duration, Instant};

#[derive(Default)]
pub(super) struct Wiggle {
    edge: Option<(Point, Instant)>,
    direction: f32,
    strokes: std::collections::VecDeque<(Instant, f32)>,
    cooldown: Option<Instant>,
}

impl Wiggle {
    pub fn reset(&mut self) {
        self.edge = None;
        self.direction = 0.;
        self.strokes.clear();
    }
    pub fn sample(&mut self, p: Point, now: Instant) -> bool {
        if self.cooldown.is_some_and(|until| now < until) {
            return false;
        }
        let Some((last, at)) = self
            .edge
            .filter(|(_, at)| now.duration_since(*at) <= Duration::from_millis(360))
        else {
            self.reset();
            self.edge = Some((p, now));
            return false;
        };
        let dx = p.x - last.x;
        if dx * self.direction > 0. {
            self.edge = Some((p, now));
            return false;
        }
        if dx.abs() < 9. {
            return false;
        }
        // The first stroke establishes direction. The next two must reverse it. Judge drift over the gesture, not one mouse sample.
        while self
            .strokes
            .front()
            .is_some_and(|(t, _)| now.duration_since(*t) > Duration::from_millis(650))
            || self.strokes.len() == 3
        {
            self.strokes.pop_front();
        }
        self.strokes
            .push_back((at, dx.abs() - (p.y - last.y).abs()));
        self.direction = dx.signum();
        self.edge = Some((p, now));
        if self.strokes.len() == 3 && self.strokes.iter().map(|(_, v)| v).sum::<f32>() > 0. {
            self.reset();
            self.cooldown = Some(now + Duration::from_secs(1));
            return true;
        }
        false
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Cue {
    start: Instant,
    phase: f32,
}
impl Cue {
    pub fn new(start: Instant) -> Self {
        Self { start, phase: 0. }
    }
    pub fn advance(mut self, at: Instant) -> Option<Self> {
        self.phase = at.saturating_duration_since(self.start).as_secs_f32() / 0.740;
        (self.phase < 1.).then_some(self)
    }
}

#[derive(Clone, Copy)]
pub(super) struct Motion {
    pub day: i64,
    pivot: Point,
    zoom: f32,
    angle: f32,
}
impl Motion {
    fn new(day: i64, pivot: Point, t: f32) -> Self {
        let keys = [
            (0., 0., 0.),
            (0.22, 1., 0.),
            (0.34, 1., -1.),
            (0.49, 1., 0.9),
            (0.63, 0.94, -0.55),
            (0.77, 0.76, 0.25),
            (1., 0., 0.),
        ];
        let i = keys
            .partition_point(|&(at, _, _)| at < t)
            .clamp(1, keys.len() - 1);
        let (a, z, r) = keys[i - 1];
        let (b, zz, rr) = keys[i];
        let u = (t - a) / (b - a);
        let u = u * u * (3. - 2. * u);
        Self {
            day,
            pivot,
            zoom: 1. + 0.09 * (z + (zz - z) * u),
            angle: (3. * (r + (rr - r) * u)).to_radians(),
        }
    }
    pub fn apply(self, f: &mut Frame) {
        let v = Vector::new(self.pivot.x, self.pivot.y);
        f.translate(v);
        f.rotate(self.angle);
        f.scale(self.zoom);
        f.translate(-v);
    }
    // Tiny-skia switches rotated text to monochrome outlines. Move each
    // label's center with the card, keeping its glyphs on the color text path.
    pub fn draw_text(self, frame: &mut Frame, center: Point, text: iced::widget::canvas::Text) {
        frame.with_save(|f| {
            f.translate(self.point(center) - Point::ORIGIN);
            f.scale(self.zoom);
            f.translate(Point::ORIGIN - center);
            f.fill_text(text);
        });
    }
    pub fn point(self, p: Point) -> Point {
        let v = p - self.pivot;
        let (s, c) = self.angle.sin_cos();
        self.pivot + Vector::new(c * v.x - s * v.y, s * v.x + c * v.y) * self.zoom
    }
}
impl Grid {
    pub fn locate(&mut self) {
        self.cue = Some(Cue::new(Instant::now()))
    }
    pub(super) fn active_at_clock(&self, i: usize, day: i64) -> bool {
        day == self.now.div_euclid(DAY) * DAY
            && self
                .blocks
                .get(i)
                .is_some_and(|b| b.start <= self.now && self.now < b.end)
    }
    // Active cards and the clock share a pivot, including across staggered lanes.
    pub(super) fn motion(&self, size: Size) -> Option<Motion> {
        let cue = self.cue?;
        if !(self.week..self.week + WEEK).contains(&self.now) || !self.ghosts.is_empty() {
            return None;
        }
        let day = self.now.div_euclid(DAY) * DAY;
        let width = (size.width - self.gutter()) / 7.;
        let x = self.gutter() + width * (((day - self.week) / DAY) as f32 + 0.5);
        let y = self.viewport.screen(self.scale.fraction_at(self.now - day)) * size.height;
        if !(0. ..=size.height).contains(&y) {
            return None;
        }
        let mut top = y;
        let mut bottom = y;
        for &(i, r, d) in self.layout.get(self, size).iter() {
            if self.active_at_clock(i, d) {
                if let Some(rect) = self.viewport.visible(r, size.height) {
                    top = top.min(rect.y.max(0.));
                    bottom = bottom.max((rect.y + rect.height).min(size.height));
                }
            }
        }
        let pivot = Point::new(x, (top + bottom) * 0.5);
        Some(Motion::new(day, pivot, cue.phase))
    }
}

#[test]
fn two_turns_allow_drift_but_reject_noise_and_vertical_travel() {
    let mut wiggle = Wiggle::default();
    let start = Instant::now();
    let mut trace = |offset, step, dx, dy| {
        [0., dx, 0., dx].into_iter().enumerate().any(|(i, x)| {
            wiggle.sample(
                Point::new(x, i as f32 * dy),
                start + Duration::from_millis(offset + i as u64 * step),
            )
        })
    };
    assert!(!trace(0, 75, 8., 0.));
    assert!(!trace(800, 75, 14., 20.));
    assert!(!trace(1600, 240, 14., 0.));
    assert!(trace(3000, 150, 11., 4.));
    assert!(!trace(3600, 75, 20., 0.));
    assert!(trace(4800, 75, 20., 0.));
}

#[test]
fn cue_uses_one_pivot_and_stops() {
    let start = Instant::now();
    let cue = Cue::new(start);
    assert!(cue.advance(start + Duration::from_millis(740)).is_none());
    let pivot = Point::new(70., 90.);
    let pose = Motion::new(0, pivot, 0.34);
    assert_eq!(pose.point(pivot), pivot);
    let center = pose.point(Point::new(70., 100.));
    let left = pose.point(Point::new(0., 100.));
    let right = pose.point(Point::new(140., 100.));
    assert!(left.y > center.y && center.y > right.y);
    assert!((left.distance(right) - 152.6).abs() < 0.01);
}
