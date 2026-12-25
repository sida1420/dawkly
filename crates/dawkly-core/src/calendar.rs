//! All times are half-open intervals in local calendar minutes.
use crate::workspace::{Activity, Block, Schedule};
pub const DAY: i64 = 1440;
pub const WEEK: i64 = 7 * DAY;

pub fn week_start(minute: i64, first_day: i64) -> i64 {
    let day = minute.div_euclid(DAY);
    (day - (day + 4 - first_day).rem_euclid(7)) * DAY
}
fn union_minutes(mut intervals: Vec<(i64, i64)>) -> i64 {
    if intervals.is_empty() {
        return 0;
    }
    intervals.sort_unstable();
    let mut total = 0;
    let (mut cur_start, mut cur_end) = intervals[0];
    for (start, end) in intervals.into_iter().skip(1) {
        if start <= cur_end {
            cur_end = cur_end.max(end);
        } else {
            total += cur_end - cur_start;
            cur_start = start;
            cur_end = end;
        }
    }
    total + (cur_end - cur_start)
}

pub fn planned_time(blocks: &[Block], week_start: i64) -> std::collections::HashMap<&str, i64> {
    planned_time_with_options(blocks, week_start, false).0
}

pub fn planned_time_with_options(
    blocks: &[Block],
    week_start: i64,
    deduplicate: bool,
) -> (std::collections::HashMap<&str, i64>, i64) {
    let mut totals = std::collections::HashMap::new();
    if !deduplicate {
        let mut overall = 0;
        for b in blocks {
            let minutes = b.end.min(week_start + WEEK) - b.start.max(week_start);
            if minutes > 0 {
                *totals.entry(b.group_id()).or_default() += minutes;
                overall += minutes;
            }
        }
        return (totals, overall);
    }
    let mut by_group: std::collections::HashMap<&str, Vec<(i64, i64)>> =
        std::collections::HashMap::new();
    let mut all = Vec::new();
    for b in blocks {
        let start = b.start.max(week_start);
        let end = b.end.min(week_start + WEEK);
        if end > start {
            by_group.entry(b.group_id()).or_default().push((start, end));
            all.push((start, end));
        }
    }
    for (group, intervals) in by_group {
        totals.insert(group, union_minutes(intervals));
    }
    (totals, union_minutes(all))
}
pub fn clock_minutes(input: &str) -> Option<i64> {
    let text = input.trim().to_ascii_uppercase();
    let period = text.ends_with("AM") || text.ends_with("PM");
    let digits = if period {
        text[..text.len() - 2].trim_end()
    } else {
        &text
    };
    let (hours, minutes) = digits.split_once(':')?;
    if !(1..=2).contains(&hours.len())
        || minutes.len() != 2
        || !hours
            .bytes()
            .chain(minutes.bytes())
            .all(|v| v.is_ascii_digit())
    {
        return None;
    }
    let mut h = hours.parse::<i64>().ok()?;
    let m = minutes.parse::<i64>().ok()?;
    if period {
        if !(1..=12).contains(&h) {
            return None;
        }
        h = h % 12 + if text.ends_with("PM") { 12 } else { 0 };
    }
    ((!period && h == 24 && m == 0) || (h < 24 && m < 60)).then_some(h * 60 + m)
}
pub fn edit_clock_range(range: (i64, i64), start: &str, end: &str) -> Option<(i64, i64)> {
    let origin = range.0.div_euclid(DAY) * DAY;
    let start = origin + clock_minutes(start)?;
    let end = origin + clock_minutes(end)?;
    let span = range.1 - range.0;
    let whole = span / DAY;
    let days = if end < start && !(span > 0 && span % DAY == 0) {
        whole + 1
    } else {
        whole
    };
    let end = end + days * DAY;
    (end > start).then_some((start, end))
}
impl Schedule {
    pub(crate) fn resolve_window(&self, start: i64, end: i64) -> Vec<Block> {
        if end <= start {
            return vec![];
        }
        let mut blocks: Vec<_> = self
            .blocks
            .iter()
            .filter(|b| b.start < end && b.end > start)
            .cloned()
            .collect();
        blocks.extend(self.repeats_in(start, end));
        blocks
    }
    pub fn in_range(&self, start: i64, end: i64) -> Vec<Block> {
        let mut blocks = self.resolve_window(start, end);
        blocks.sort_by_key(|b| (b.start, std::cmp::Reverse(b.end)));
        blocks
    }
    pub fn put(&mut self, block: Block) {
        if let Some(existing) = self.blocks.iter_mut().find(|b| b.id == block.id) {
            *existing = block;
        } else {
            self.blocks.push(block);
        }
    }
    pub fn activity(&self, id: &str) -> Option<&Activity> {
        self.activities.iter().find(|a| a.id == id)
    }
}
impl Block {
    pub fn group_id(&self) -> &str {
        if self.standalone() {
            &self.id
        } else {
            &self.activity_id
        }
    }
    pub fn titled(id: String, title: String, color: String, start: i64, end: i64) -> Self {
        Self {
            id,
            activity_id: String::new(),
            color,
            start,
            end,
            profile: crate::workspace::BlockProfile {
                title: Some(title),
                ..Default::default()
            },
        }
    }
    pub fn for_activity(id: String, activity: &Activity, start: i64, end: i64) -> Self {
        Self {
            id,
            activity_id: activity.id.clone(),
            color: activity.color.clone(),
            start,
            end,
            profile: crate::workspace::BlockProfile {
                alerts: activity.profile.alerts.clone(),
                description: Some(activity.profile.description.clone().unwrap_or_default()),
                description_override: Some(false),
                ..Default::default()
            },
        }
    }
    pub fn has_custom_description(&self) -> bool {
        self.profile
            .description_override
            .unwrap_or(self.profile.description.is_some())
    }
    pub fn set_description(&mut self, value: String) {
        self.profile.description = Some(value);
        self.profile.description_override = Some(true);
    }
    pub fn change_activity(&mut self, activity: &Activity, description: Option<String>) {
        if let Some(value) = description {
            self.set_description(value);
        } else if !self.has_custom_description() && self.activity_id != activity.id {
            self.profile.description_override = Some(false);
            self.profile.description =
                Some(activity.profile.description.clone().unwrap_or_default());
        }
        self.profile.title = None;
        self.profile.icon = None;
        self.activity_id = activity.id.clone();
    }
    pub fn independent_copy(&self, id: String) -> Self {
        let mut copy = self.clone();
        copy.id = id;
        copy.profile.note = None;
        copy.profile.reaction = None;
        copy.profile.series_id = None;
        copy.profile.original_day = None;
        copy.profile.original_start = None;
        copy
    }
    pub fn shifted(&self, delta: i64) -> Self {
        Self {
            start: self.start + delta,
            end: self.end + delta,
            ..self.clone()
        }
    }
}

// A pre-existing overlap is not a reason to push a neighbor.
fn push(week: &[Block], source: &Block, target: i64, later: bool) -> Option<Vec<Block>> {
    let origin = source.start.div_euclid(DAY) * DAY;
    if source.end > origin + DAY {
        return None;
    }
    let day = target.div_euclid(DAY) * DAY;
    let (mut low, mut high) = (day, day + DAY);
    let mut neighbors = Vec::new();
    for b in week.iter().filter(|b| b.start < day + DAY && b.end > day) {
        if b.id == source.id {
            continue;
        }
        if b.start < day {
            low = low.max(b.end)
        } else if b.end > day + DAY {
            high = high.min(b.start)
        } else {
            neighbors.push(b)
        }
    }
    neighbors.sort_by_key(|b| (b.start, std::cmp::Reverse(b.end)));
    if !later {
        neighbors.reverse()
    }
    let length = source.end - source.start;
    if high - low < length {
        return None;
    }
    let mut start = target.clamp(low, high - length);
    while start >= low && start + length <= high {
        // Backing out at a day boundary must not cross the source.
        // On a reversal the direction of travel can differ from the
        // displacement relative to the original start.
        if origin == day && start.cmp(&source.start) != target.cmp(&source.start) {
            break;
        }
        let mut moved = vec![source.shifted(start - source.start)];
        let mut shifted: Vec<(&Block, usize)> = Vec::new();
        let mut excess = 0;
        for b in &neighbors {
            let beyond = |edge: &Block| {
                if later {
                    edge.end - b.start
                } else {
                    edge.start - b.end
                }
            };
            let mut delta = if b.start < start + length && b.end > start {
                beyond(&moved[0])
            } else {
                0
            };
            for (old, index) in &shifted {
                if later && old.end <= b.start {
                    delta = delta.max(beyond(&moved[*index]))
                }
                if !later && old.start >= b.end {
                    delta = delta.min(beyond(&moved[*index]))
                }
            }
            if delta == 0 {
                continue;
            }
            let next = b.shifted(delta);
            excess = excess.max(if later {
                next.end - high
            } else {
                low - next.start
            });
            shifted.push((b, moved.len()));
            moved.push(next);
        }
        if excess == 0 {
            return Some(moved);
        }
        start += if later { -excess } else { excess };
    }
    None
}

#[derive(PartialEq, Clone, Copy, Debug)]
pub enum Transfer {
    Move,
    Copy,
    Push,
}
impl Transfer {
    pub fn from_modifiers(control: bool, alt: bool) -> Self {
        match (control, alt) {
            (true, false) => Self::Copy,
            (false, true) => Self::Push,
            _ => Self::Move,
        }
    }

    /// Use the resolved week from the timetable, including projected occurrences.
    /// Copies keep their source IDs until the edit is accepted.
    pub fn plan(self, sources: &[&Block], target: i64, week: &[Block]) -> Option<Vec<Block>> {
        self.plan_drag(sources, target, week, std::cmp::Ordering::Equal)
    }
    pub fn plan_drag(
        self,
        sources: &[&Block],
        target: i64,
        week: &[Block],
        vertical: std::cmp::Ordering,
    ) -> Option<Vec<Block>> {
        use crate::workspace::recurrence::{FIRST_MINUTE, LAST_MINUTE};
        let anchor = *sources.first()?;
        if !(FIRST_MINUTE..LAST_MINUTE).contains(&target) || target == anchor.start {
            return None;
        }
        let shift = target - anchor.start;
        let blocks = match self {
            Transfer::Push if sources.len() == 1 => {
                let later = match vertical {
                    std::cmp::Ordering::Less => false,
                    std::cmp::Ordering::Greater => true,
                    std::cmp::Ordering::Equal => {
                        target.rem_euclid(DAY) >= anchor.start.rem_euclid(DAY)
                    }
                };
                push(week, anchor, target, later)?
            }
            Transfer::Push => return None,
            Transfer::Move => sources.iter().map(|s| s.shifted(shift)).collect(),
            Transfer::Copy => sources
                .iter()
                .map(|s| s.independent_copy(s.id.clone()).shifted(shift))
                .collect(),
        };
        blocks
            .iter()
            .all(|b| b.start >= FIRST_MINUTE && b.end <= LAST_MINUTE)
            .then_some(blocks)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn activity() -> Activity {
        Activity {
            id: "a".into(),
            name: "Study".into(),
            color: "#347660".into(),
            profile: Default::default(),
        }
    }
    #[test]
    fn independent_push() {
        let mut s = Schedule::default();
        for (id, start, end) in [
            ("a", 0, 30),
            ("b", 60, 120),
            ("c", 90, 100),
            ("d", 120, 150),
        ] {
            s.put(Block::for_activity(id.into(), &activity(), start, end));
        }
        let moved = push(&s.blocks, &s.blocks[0], 45, true).unwrap();
        assert_eq!(
            moved
                .iter()
                .map(|b| (b.id.as_str(), b.start))
                .collect::<Vec<_>>(),
            [("a", 45), ("b", 75), ("d", 135)]
        );
    }
    #[test]
    fn intentional_blank_survives_activity_change() {
        let mut a = activity();
        let mut block = Block::for_activity("b".into(), &a, 0, 60);
        a.id = "c".into();
        a.profile.description = Some("Review".into());
        block.change_activity(&a, None);
        assert_eq!(block.profile.description.as_deref(), Some("Review"));
        block.change_activity(&a, Some(String::new()));
        block.change_activity(&activity(), None);
        assert_eq!(block.profile.description.as_deref(), Some(""));
    }
    #[test]
    fn group_copy_is_independent_and_bounded() {
        let mut s = Schedule::default();
        let a = Activity {
            id: "a".into(),
            name: "Work".into(),
            color: "#111111".into(),
            profile: Default::default(),
        };
        let mut one = Block::for_activity("one".into(), &a, 100, 136);
        one.profile.note = Some("Private".into());
        one.profile.reaction = Some("👍".into());
        let two = Block::for_activity("two".into(), &a, 200, 250);
        s.blocks = vec![one.clone(), two.clone()];
        let sources = [&one, &two];
        assert!(Transfer::Push.plan(&sources, 110, &s.blocks).is_none());
        assert!(Transfer::Move
            .plan(&sources, 99_999_890, &s.blocks)
            .is_none());
        let copy = Transfer::Copy.plan(&sources, 1439, &s.blocks).unwrap();
        assert!(copy[0].profile.note.is_none() && copy[0].profile.reaction.is_none());
        assert_eq!((copy[0].end, copy[1].start), (1475, 1539));
        let moved = Transfer::Move.plan(&sources, 1439, &s.blocks).unwrap();
        assert_eq!(moved[0].profile.note, one.profile.note);
    }
}
