//! Vertical position in fractions of a day, independent of DPI and window size.
use dawkly_core::scale::DayScale;
use iced::{mouse, Point, Rectangle};

const LEVELS: [f32; 6] = [1., 1.25, 1.5, 2., 2.5, 3.];

#[derive(Default, Clone, Copy, Debug, PartialEq)]
pub struct Viewport {
    level: usize,
    top: f32,
}
impl Viewport {
    pub fn zoom(self) -> f32 {
        LEVELS[self.level]
    }
    pub fn day(self, screen: f32) -> f64 {
        f64::from(self.top + screen / self.zoom())
    }
    pub fn screen(self, day: f64) -> f32 {
        (day as f32 - self.top) * self.zoom()
    }

    pub fn step(self, delta: i32, anchor: f32) -> Self {
        let level = (self.level as i32 + delta).clamp(0, LEVELS.len() as i32 - 1) as usize;
        if self.level == level {
            return self;
        }
        Self::at(level, self.day(anchor) as f32, anchor)
    }
    fn at(level: usize, day: f32, anchor: f32) -> Self {
        let span = 1. / LEVELS[level];
        Self {
            level,
            top: (day - anchor * span).clamp(0., 1. - span),
        }
    }
    pub fn scroll(self, amount: f32) -> Self {
        Self::at(self.level, self.top + amount / self.zoom(), 0.)
    }
    pub fn saved(self, scale: &DayScale) -> (f32, i64) {
        (self.zoom(), scale.minute_at(self.day(0.5)).round() as i64)
    }
    pub fn restore((zoom, minute): (f32, i64), scale: &DayScale) -> Self {
        let level = LEVELS
            .iter()
            .position(|&z| z.to_bits() == zoom.to_bits())
            .unwrap_or(0);
        Self::at(level, scale.fraction_at(minute) as f32, 0.5)
    }

    pub fn wheel(self, delta: mouse::ScrollDelta, anchor: f32, height: f32, ctrl: bool) -> Self {
        let amount = match delta {
            mouse::ScrollDelta::Lines { y, .. } => y * 30.,
            mouse::ScrollDelta::Pixels { y, .. } => y,
        };
        if ctrl && amount != 0. {
            self.step(amount.signum() as i32, anchor)
        } else {
            self.scroll(-amount / height)
        }
    }
    pub fn offset(self, height: f32) -> f32 {
        self.top * self.zoom() * height
    }
    pub fn visible(self, mut rect: Rectangle, height: f32) -> Option<Rectangle> {
        rect.y -= self.offset(height);
        (rect.y < height && rect.y + rect.height > 0.).then_some(rect)
    }
}

pub struct Stretch {
    pub origin: Point,
    pub initial: Viewport,
}
impl Stretch {
    pub fn preview(&self, y: f32, height: f32) -> Viewport {
        let step = ((y - self.origin.y) / 40.) as i32;
        self.initial.step(step, self.origin.y / height)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zoom_anchors_time_and_fit_resets_scroll() {
        let fit = Viewport::default();
        let view = fit.step(3, 0.3);
        assert_eq!(view.zoom(), 2.);
        assert!((view.day(0.3) - 0.3).abs() < 1e-6);
        let bottom = view.scroll(10.);
        assert_eq!(bottom.day(1.), 1.);
        assert_eq!(bottom.step(-10, 0.2), fit);
        assert_eq!(bottom.scroll(-10.).day(0.), 0.);
    }
    #[test]
    fn restore_keeps_center_minute_and_rejects_unknown_levels() {
        let scale = DayScale::default();
        let view = Viewport::restore((2.5, 840), &scale);
        assert_eq!(view.saved(&scale), (2.5, 840));
        assert_eq!(Viewport::restore((0., 500), &scale), Viewport::default());
    }
}
