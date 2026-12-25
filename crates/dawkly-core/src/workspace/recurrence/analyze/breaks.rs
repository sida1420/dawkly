use super::{patterns::WINDOW, Block, RepeatRule, DAY};

impl RepeatRule {
    pub(super) fn recently_moved<'a>(
        &self,
        blocks: &'a [Block],
        now: i64,
        until: i64,
    ) -> Option<[&'a Block; 2]> {
        let current = self.periods.last()?;
        let mut next = (now - current.minute).div_euclid(DAY) + 1;
        loop {
            let day = current.next_day(self.first_day, next)?;
            if !self.deleted_days.contains(&day) {
                break;
            }
            next = day + 1;
        }
        // Compare scheduled slots, never just the last two edited records.
        // A planned change is evidence immediately. Stop at the last explicit
        // exception, so untouched future slots cannot erase a planned pair.
        let planned = blocks
            .iter()
            .filter(|b| b.profile.series_id.as_ref() == Some(&self.id))
            .filter_map(|b| b.profile.original_start)
            .filter(|&t| t >= now && t < until)
            .max();
        let since = planned.unwrap_or(now) - WINDOW * DAY;
        let mut slots = Vec::new();
        for p in self
            .periods
            .iter()
            .rev()
            .take_while(|p| current.same_cadence(p))
        {
            let mut lower = (since - p.minute + DAY - 1).div_euclid(DAY);
            while let Some(day) = p.next_day(self.first_day, lower) {
                let start = day * DAY + p.minute;
                if start + p.duration > now && planned.is_none_or(|last| start > last) {
                    break;
                }
                slots.push(day);
                lower = day + 1;
            }
            if slots.len() >= 2 || p.from_day * DAY <= since {
                break;
            }
        }
        slots.sort_unstable();
        let [.., previous, latest] = slots.as_slice() else {
            return None;
        };
        let moved = |day: &i64| {
            blocks.iter().find(|b| {
                b.profile.series_id.as_ref() == Some(&self.id)
                    && b.profile.original_day == Some(*day)
                    && (b.end <= now
                        || b.profile
                            .original_start
                            .is_some_and(|t| t >= now && t < until))
                    && b.profile.original_start.is_some_and(|t| t != b.start)
            })
        };
        Some([moved(previous)?, moved(latest)?])
    }
}
