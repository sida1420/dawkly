use tauri::{Monitor, PhysicalPosition, PhysicalSize};

pub(super) const PANEL_WIDTH: u32 = 264;
pub(super) const SHADOW_SPACE: u32 = 10;
pub(super) const FLYOUT_OFFSET: u32 = 148;

#[derive(Clone, Copy)]
struct WorkArea {
    origin: PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    scale: f64,
}

#[derive(Clone, Copy)]
pub(super) struct Anchor {
    point: PhysicalPosition<f64>,
    work: Option<WorkArea>,
    pub(super) flyout_left: bool,
}

impl Anchor {
    pub(super) fn new(point: PhysicalPosition<f64>, monitor: Option<&Monitor>) -> Self {
        let work = monitor.map(|monitor| WorkArea {
            origin: monitor.work_area().position,
            size: monitor.work_area().size,
            scale: monitor.scale_factor(),
        });
        Self::with_work_area(point, work)
    }

    fn with_work_area(point: PhysicalPosition<f64>, work: Option<WorkArea>) -> Self {
        let flyout_left = work.is_some_and(|work| {
            let right = f64::from(work.origin.x) + f64::from(work.size.width);
            right - point.x < f64::from(FLYOUT_OFFSET + SHADOW_SPACE) * work.scale
        });
        Self {
            point,
            work,
            flyout_left,
        }
    }

    pub(super) fn layout(
        self,
        height: u32,
        flyout: bool,
    ) -> (PhysicalSize<u32>, Option<PhysicalPosition<i32>>) {
        let scale = self.work.map_or(1.0, |work| work.scale);
        let base_width = PANEL_WIDTH + 2 * SHADOW_SPACE;
        let width = base_width + if flyout { FLYOUT_OFFSET } else { 0 };
        let height = height.clamp(48, 440) + 2 * SHADOW_SPACE;
        let size = PhysicalSize::new(
            (f64::from(width) * scale).round() as u32,
            (f64::from(height) * scale).ceil() as u32,
        );
        let position = self.work.map(|work| {
            let left = work.origin.x;
            let top = work.origin.y;
            let right = left + work.size.width as i32;
            let bottom = top + work.size.height as i32;
            let base_width = (f64::from(base_width) * scale).round() as i32;
            let width = size.width as i32;
            let height = size.height as i32;
            let x = self.point.x.round() as i32;
            let y = self.point.y.round() as i32;
            let mut x = (x - base_width).clamp(left, (right - base_width).max(left));
            if self.flyout_left {
                x -= width - base_width;
            }
            let y = if y - height >= top { y - height } else { y };
            PhysicalPosition::new(
                x.clamp(left, (right - width).max(left)),
                y.clamp(top, (bottom - height).max(top)),
            )
        });
        (size, position)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn left_flyout_keeps_the_panel_in_place_on_a_scaled_monitor() {
        let work = WorkArea {
            origin: PhysicalPosition::new(-1920, 0),
            size: PhysicalSize::new(1920, 1040),
            scale: 1.25,
        };
        let anchor = Anchor::with_work_area(PhysicalPosition::new(-24.0, 1020.0), Some(work));
        assert!(anchor.flyout_left);
        let (panel, panel_pos) = anchor.layout(160, false);
        let (expanded, expanded_pos) = anchor.layout(160, true);
        let (panel_pos, expanded_pos) = (panel_pos.unwrap(), expanded_pos.unwrap());
        assert_eq!(
            panel_pos.x + panel.width as i32,
            expanded_pos.x + expanded.width as i32
        );
        assert_eq!(panel_pos.y, expanded_pos.y);
    }

    #[test]
    fn right_flyout_and_shadow_fit_near_the_top_left() {
        let work = WorkArea {
            origin: PhysicalPosition::new(0, 48),
            size: PhysicalSize::new(720, 532),
            scale: 1.0,
        };
        let anchor = Anchor::with_work_area(PhysicalPosition::new(20.0, 50.0), Some(work));
        assert!(!anchor.flyout_left);
        let (size, pos) = anchor.layout(100, true);
        let pos = pos.unwrap();
        assert_eq!(pos, PhysicalPosition::new(0, 50));
        assert!(pos.x + size.width as i32 <= work.size.width as i32);
        assert!(pos.y + size.height as i32 <= work.origin.y + work.size.height as i32);
    }
}
