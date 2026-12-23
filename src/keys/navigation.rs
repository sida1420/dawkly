use crate::timetable::Grid;
use dawkly_core::calendar::DAY;
use iced::keyboard::key::Named;

impl Grid {
    pub(super) fn creation_slot(&self) -> i64 {
        if let Some(t) = self.slot {
            return t;
        }
        let day = if (self.week..self.week + dawkly_core::calendar::WEEK).contains(&self.now) {
            self.now.div_euclid(DAY) * DAY
        } else {
            self.week
        };
        let minute = if self.viewport.zoom() == 1. {
            480
        } else {
            let top = self.scale.minute_at(self.viewport.day(0.));
            ((top / self.snap as f64).ceil() as i64 * self.snap).min(DAY - self.snap)
        };
        day + minute
    }

    pub(super) fn current(&self) -> Option<usize> {
        self.focus.or_else(|| self.selected.first().copied())
    }

    pub(super) fn toggle_focus(&mut self) {
        let Some(i) = self.current() else { return };
        self.focus = Some(i);
        if self.selected.contains(&i) {
            self.selected.retain(|&n| n != i);
        } else {
            self.selected.push(i);
        }
    }

    pub fn segment_start(&self, i: usize) -> i64 {
        let b = &self.blocks[i];
        self.segment
            .filter(|&day| b.start < day + DAY && day < b.end)
            .unwrap_or(self.week)
            .max(b.start)
    }

    pub(super) fn navigate(&mut self, key: Named, shift: bool, ctrl: bool) {
        let back = key == Named::ArrowUp || key == Named::ArrowLeft || (shift && key == Named::Tab);
        let horizontal = matches!(key, Named::ArrowLeft | Named::ArrowRight);
        let current = self.current().map(|i| (self.segment_start(i), i));
        let at = current.map(|p| p.0).or(self.slot);
        // Match the visible day slices, including continuations from last week.
        let mut rows = Vec::new();
        for (i, b) in self.blocks.iter().enumerate() {
            let mut t = b.start.max(self.week);
            while t < b.end.min(self.week + 7 * DAY) {
                rows.push((t, i));
                t = (t.div_euclid(DAY) + 1) * DAY;
            }
        }
        rows.sort_unstable();
        if rows.is_empty() {
            let t = self.creation_slot();
            let delta = match key {
                Named::ArrowRight => DAY,
                Named::ArrowLeft => -DAY,
                Named::ArrowUp => -self.snap,
                Named::ArrowDown => self.snap,
                _ => 0,
            };
            self.slot = Some(if (self.week..self.week + 7 * DAY).contains(&(t + delta)) {
                t + delta
            } else {
                t
            });
            return;
        }
        let target = match (key, at) {
            (Named::Home, _) => rows.first(),
            (Named::End, _) => rows.last(),
            (_, Some(t)) if horizontal => {
                let day = t.div_euclid(DAY);
                rows.iter()
                    .filter(|&&(s, _)| {
                        if back {
                            s.div_euclid(DAY) < day
                        } else {
                            s.div_euclid(DAY) > day
                        }
                    })
                    .min_by_key(|&&(s, i)| {
                        let d = s.div_euclid(DAY);
                        let probe = d * DAY + t.rem_euclid(DAY);
                        let end = self.blocks[i].end.min((d + 1) * DAY);
                        let gap = if (s..end).contains(&probe) {
                            -1
                        } else {
                            (probe - s).abs().min((probe - end).abs())
                        };
                        ((d - day).abs(), gap, i)
                    })
            }
            _ => {
                let pos = current.and_then(|p| rows.binary_search(&p).ok());
                let n = rows.len();
                (1..=n).find_map(|step| {
                    let j = if back {
                        (pos.unwrap_or(0) + n - step) % n
                    } else {
                        (pos.unwrap_or(n - 1) + step) % n
                    };
                    if key != Named::Tab && pos.is_some_and(|p| if back { j >= p } else { j <= p })
                    {
                        return None;
                    }
                    (Some(rows[j].1) != self.current()).then_some(&rows[j])
                })
            }
        };
        let Some(&(at, i)) = target else { return };
        self.segment = Some(at.div_euclid(DAY) * DAY);
        self.slot = None;
        self.focus = Some(i);
        if !ctrl {
            self.selected = vec![i];
        }
        let start = at.rem_euclid(DAY);
        let y = self.viewport.screen(self.scale.fraction_at(start));
        if !(0.0..=0.9).contains(&y) {
            self.viewport = self.viewport.scroll(y - 0.25);
        }
    }
}
