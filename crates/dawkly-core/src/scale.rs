//! Fit one day to a unit interval. The same map drives drawing and input.
use crate::{
    calendar::{DAY, WEEK},
    workspace::Schedule,
};

fn circular_distance(start: usize, len: usize, minutes: &[i64; 24]) -> i64 {
    let center = (2 * start + len) as i64;
    minutes
        .iter()
        .enumerate()
        .map(|(h, &m)| {
            let delta = (2 * h as i64 + 1 - center + 24).rem_euclid(48) - 24;
            m * delta
        })
        .sum::<i64>()
        .abs()
}

// Find the shortest whole-hour window covering 85% of occupied minutes.
// Ties prefer non-wrapping windows, then centered closest to the schedule's weighted mean.
fn active_hours(
    periods: impl IntoIterator<Item = (i64, i64)>,
    week: i64,
) -> Option<(usize, usize)> {
    let mut intervals: Vec<_> = periods.into_iter().collect();
    intervals.sort_unstable();
    let mut through = week - WEEK;
    let mut minutes = [0_i64; 24];
    for (start, end) in intervals {
        let mut at = start.max(through);
        let stop = end.min(week + WEEK);
        while at < stop {
            let hour = at.div_euclid(60);
            let next = stop.min((hour + 1) * 60);
            minutes[hour.rem_euclid(24) as usize] += next - at;
            at = next;
        }
        through = through.max(stop);
    }
    let total = minutes.iter().sum::<i64>();
    if total == 0 {
        return None;
    }
    if minutes.iter().all(|&m| m == minutes[0]) {
        return Some((0, 24));
    }
    let twice_center = minutes
        .iter()
        .enumerate()
        .map(|(h, &m)| (2 * h as i64 + 1) * m)
        .sum::<i64>();
    for len in 8..=24 {
        let max_start = if len == 24 { 0 } else { 23 };
        let (start, covered) = (0..=max_start)
            .map(|start| {
                let end = start + len;
                let linear = end <= 24;
                let sum: i64 = (start..end).map(|h| minutes[h % 24]).sum();
                let distance = if linear {
                    (twice_center - (2 * start + len) as i64 * total).abs()
                } else {
                    circular_distance(start, len, &minutes)
                };
                ((sum, linear, -distance, -(start as i64)), (start, sum))
            })
            .max_by_key(|(rank, _)| *rank)?
            .1;
        if covered * 100 >= total * 85 {
            return Some((start, start + len));
        }
    }
    None
}

pub const RATIOS: [f64; 5] = [1., 1.25, 1.5, 1.75, 2.];

pub struct DayScale([f64; 25]);

impl Default for DayScale {
    fn default() -> Self {
        Self::new(None, 1.)
    }
}
impl DayScale {
    pub fn for_schedule(schedule: &Schedule, week: i64, ratio: f64) -> Self {
        if ratio == 1. || !RATIOS.contains(&ratio) {
            return Self::default();
        }
        let blocks = schedule.in_range(week - WEEK, week + WEEK);
        Self::new(
            active_hours(blocks.iter().map(|b| (b.start, b.end)), week),
            ratio,
        )
    }

    fn new(range: Option<(usize, usize)>, ratio: f64) -> Self {
        let mut offsets = [0.; 25];
        let (start, end) = range.unwrap_or((0, 24));
        for h in 0..24 {
            let middle = h as f64 + 0.5;
            let distance = if end <= 24 {
                (start as f64 - middle).max(middle - end as f64)
            } else {
                (middle - (end - 24) as f64).min(start as f64 - middle)
            };
            let t = (1. - distance / 4.).clamp(0., 1.);
            let weight = 1. + (ratio - 1.) * t * t * (3. - 2. * t);
            offsets[h + 1] = offsets[h] + weight;
        }
        let total = offsets[24];
        Self(offsets.map(|v| v / total))
    }

    pub fn fraction_at(&self, minute: i64) -> f64 {
        let m = minute.clamp(0, DAY) as usize;
        let hour = (m / 60).min(23);
        let start = self.0[hour];
        start + (self.0[hour + 1] - start) * ((m - hour * 60) as f64 / 60.)
    }

    pub fn minute_at(&self, fraction: f64) -> f64 {
        let position = fraction.clamp(0., 1.);
        let hour = self.0.partition_point(|&v| v <= position).clamp(1, 24) - 1;
        let start = self.0[hour];
        (hour as f64 + (position - start) / (self.0[hour + 1] - start)) * 60.
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coverage_uses_disjoint_minutes_from_this_and_last_week_only() {
        let shifts = [7, 8, 14, 15].map(|d| (d * DAY + 540, d * DAY + 1020));
        let overlaps = [(16 * DAY, 16 * DAY + 120); 8];
        let outside = [(2 * DAY, 3 * DAY), (21 * DAY, 22 * DAY)];
        assert_eq!(active_hours(outside, 14 * DAY), None);
        assert_eq!(
            active_hours(shifts.into_iter().chain(overlaps).chain(outside), 14 * DAY),
            Some((9, 17))
        );
        assert_eq!(active_hours([(600, 660)], 0), Some((6, 14)));
        assert_eq!(active_hours([(-60, 0)], 0), Some((16, 24)));
        assert_eq!(active_hours([(0, DAY)], 0), Some((0, 24)));
    }
    #[test]
    fn fractions_and_hit_testing_are_inverse_even_in_the_taper() {
        for range in [
            None,
            Some((0, 8)),
            Some((9, 17)),
            Some((16, 24)),
            Some((0, 24)),
        ] {
            for ratio in [1., 1.25, 1.5, 1.75, 2.] {
                let scale = DayScale::new(range, ratio);
                assert_eq!(scale.minute_at(-1.), 0.);
                assert_eq!(scale.minute_at(1.1), DAY as f64);
                for m in 0..=DAY {
                    assert!((scale.minute_at(scale.fraction_at(m)) - m as f64).abs() < 1e-8);
                }
            }
        }
        let scale = DayScale::new(Some((8, 16)), 2.);
        let step = |h: i64| scale.fraction_at((h + 1) * 60) - scale.fraction_at(h * 60);
        assert!((step(8) - 2. * step(0)).abs() < 1e-10);
        assert!(step(4) < step(5) && step(5) < step(6) && step(6) < step(7) && step(7) < step(8));
    }
    #[test]
    fn midnight_wrapping_schedules_keep_active_range_and_inverse() {
        assert_eq!(
            active_hours([(22 * 60, 26 * 60)], 0),
            Some((20, 28))
        );
        assert_eq!(
            active_hours([(23 * 60, 30 * 60)], 0),
            Some((22, 30))
        );
        let scale = DayScale::new(Some((20, 28)), 2.);
        for m in 0..=DAY {
            assert!((scale.minute_at(scale.fraction_at(m)) - m as f64).abs() < 1e-8);
        }
        let step = |h: i64| scale.fraction_at((h + 1) * 60) - scale.fraction_at(h * 60);
        assert!((step(0) - 2. * step(10)).abs() < 1e-10);
        assert!((step(22) - 2. * step(10)).abs() < 1e-10);
        assert!(step(6) > step(7) && step(16) < step(17));
    }
}
