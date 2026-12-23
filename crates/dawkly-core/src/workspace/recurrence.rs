//! Local-wall recurrence for native reminders, tray lookahead and history.
//! Preserve slot identity when changing cadence or bounds.
use super::{Block, Result, Schedule};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

use crate::calendar::DAY;
mod analyze;
mod edit;
pub use analyze::{Suggestion, SuggestionKind};
pub use edit::{RepeatPlan, RepeatSettings};
pub(crate) const FIRST_MINUTE: i64 = -10_000_000;
pub(crate) const LAST_MINUTE: i64 = 100_000_000;
const FIRST_DAY: i64 = FIRST_MINUTE.div_euclid(DAY);
const LAST_DAY: i64 = LAST_MINUTE / DAY;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RepeatRule {
    id: String,
    first_day: i64,
    pub(super) template: Block,
    periods: Vec<Period>,
    deleted_days: Vec<i64>,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Days,
    Weeks,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct Period {
    unit: Unit,
    interval: i64,
    weekdays: Vec<i64>,
    anchor_day: i64,
    from_day: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    until_day: Option<i64>,
    minute: i64,
    duration: i64,
}

impl Period {
    fn same_cadence(&self, other: &Self) -> bool {
        self.unit == other.unit
            && self.interval == other.interval
            && (self.unit == Unit::Days
                || self.weekdays.len() == other.weekdays.len()
                    && self.weekdays.iter().all(|day| other.weekdays.contains(day)))
    }
    pub fn valid(&self, first_day: i64) -> bool {
        if !((1..=i64::from(i32::MAX)).contains(&self.interval)
            && (0..DAY).contains(&self.minute)
            && (1..=LAST_MINUTE - FIRST_MINUTE).contains(&self.duration)
            && (FIRST_DAY..=LAST_DAY).contains(&self.anchor_day)
            && (self.anchor_day..=LAST_DAY).contains(&self.from_day)
            && self
                .until_day
                .is_none_or(|end| (self.from_day..=LAST_DAY).contains(&end))
            && (self.unit == Unit::Days || !self.weekdays.is_empty())
            && self.weekdays.len() <= 7
            && self
                .weekdays
                .iter()
                .enumerate()
                .all(|(index, day)| (0..=6).contains(day) && !self.weekdays[..index].contains(day)))
        {
            return false;
        }
        match self.unit {
            Unit::Days => self.duration <= self.interval.saturating_mul(DAY),
            Unit::Weeks => {
                let stride_days = self.interval.saturating_mul(7);
                let mut days: Vec<_> = self
                    .weekdays
                    .iter()
                    .map(|d| (d - first_day).rem_euclid(7))
                    .collect();
                days.sort_unstable();
                let min_gap = days
                    .windows(2)
                    .map(|w| w[1] - w[0])
                    .chain(std::iter::once(
                        days[0] + stride_days - days[days.len() - 1],
                    ))
                    .min()
                    .unwrap_or(0);
                self.duration <= min_gap.saturating_mul(DAY)
            }
        }
    }

    // Seek directly into sparse cadences, even for a distant tray "Next".
    fn next_day(&self, first_day: i64, from: i64) -> Option<i64> {
        let lower = from
            .max(self.from_day)
            .max((FIRST_MINUTE - self.minute - 1).div_euclid(DAY) + 1);
        let upper = self
            .until_day
            .unwrap_or(LAST_DAY)
            .min((LAST_MINUTE - self.minute - self.duration).div_euclid(DAY));
        if lower > upper {
            return None;
        }
        let day = match self.unit {
            Unit::Days => lower + (self.anchor_day - lower).rem_euclid(self.interval),
            Unit::Weeks => {
                // Day zero is Thursday. Capture the creation weekday, not today's setting.
                let origin = self.anchor_day - (self.anchor_day + 4 - first_day).rem_euclid(7);
                let stride = self.interval * 7;
                self.weekdays
                    .iter()
                    .map(|day| {
                        let initial = origin + (day - first_day).rem_euclid(7);
                        lower + (initial - lower).rem_euclid(stride)
                    })
                    .min()?
            }
        };
        (day <= upper).then_some(day)
    }
}

impl RepeatRule {
    fn matches(&self, day: i64) -> bool {
        let i = self
            .periods
            .partition_point(|period| period.from_day <= day);
        i > 0 && self.periods[i - 1].next_day(self.first_day, day) == Some(day)
    }

    fn occurrence(&self, period: &Period, day: i64) -> Block {
        let start = day * DAY + period.minute;
        let mut block = self.template.clone();
        block.id = format!("repeat:{}:{day}", self.id);
        block.start = start;
        block.end = start + period.duration;
        block.profile.series_id = Some(self.id.clone());
        block.profile.original_day = Some(day);
        block.profile.original_start = Some(start);
        block
    }
}

impl Schedule {
    pub(super) fn validate_repeats(&self, activities: &HashSet<&String>) -> Result<()> {
        let mut rules = HashMap::new();
        let mut reserved = HashSet::new();
        for rule in &self.series {
            let template = &rule.template;
            if rule.id.is_empty()
                || rules.insert(rule.id.as_str(), rule).is_some()
                || !(0..=1).contains(&rule.first_day)
                || template.standalone()
                || !template.valid_title(activities)
                || !super::valid_color(&template.color)
                || template
                    .profile
                    .description
                    .as_deref()
                    .is_some_and(|d| d.encode_utf16().count() > 500)
                || template.id.is_empty()
                || template.start < FIRST_MINUTE
                || template.end > LAST_MINUTE
                || template.end <= template.start
                || template.profile.series_id.is_some()
                || template.profile.original_day.is_some()
                || template.profile.original_start.is_some()
                || template.profile.note.is_some()
                || template.profile.reaction.is_some()
                || rule.periods.is_empty()
                || rule.periods.iter().any(|p| !p.valid(rule.first_day))
                || rule
                    .periods
                    .windows(2)
                    .any(|pair| pair[0].until_day.is_none_or(|end| end >= pair[1].from_day))
            {
                return Err("Invalid repeat template, activity, or cadence.".into());
            }
            for &day in &rule.deleted_days {
                if !rule.matches(day) || !reserved.insert((rule.id.as_str(), day)) {
                    return Err("Invalid or duplicate repeat deletion.".into());
                }
            }
        }
        for block in &self.blocks {
            let profile = &block.profile;
            match (
                profile.series_id.as_deref(),
                profile.original_day,
                profile.original_start,
            ) {
                (None, None, None) => {}
                (Some(id), Some(day), Some(start))
                    if start.div_euclid(DAY) == day
                        && rules.get(id).is_some_and(|rule| rule.matches(day))
                        && reserved.insert((id, day)) => {}
                _ => return Err("Invalid or duplicate repeat occurrence.".into()),
            }
            // A detached block may retain a generated ID after its rule ends, but
            // cannot shadow a generated slot in a still-live rule.
            if let Some((id, raw)) = block
                .id
                .strip_prefix("repeat:")
                .and_then(|s| s.rsplit_once(':'))
            {
                if let (Some(rule), Ok(day)) = (rules.get(id), raw.parse::<i64>()) {
                    if rule.matches(day)
                        && (profile.series_id.as_deref(), profile.original_day)
                            != (Some(id), Some(day))
                    {
                        return Err("A block ID conflicts with an existing repeat.".into());
                    }
                }
            }
        }
        Ok(())
    }

    // Stored blocks own their slots regardless of where they moved. Callers
    // combine these generated blocks with persisted blocks by actual time.
    fn generated(&self, from: i64, until: i64, lookahead: usize) -> Vec<Block> {
        let mut blocks = Vec::new();
        if self.series.is_empty() {
            return blocks;
        }
        let mut reserved: HashSet<_> = self
            .blocks
            .iter()
            .filter_map(|block| {
                Some((
                    block.profile.series_id.as_deref()?,
                    block.profile.original_day?,
                ))
            })
            .collect();
        'rules: for rule in &self.series {
            reserved.extend(rule.deleted_days.iter().map(|&day| (rule.id.as_str(), day)));
            let mut remaining = lookahead;
            for period in &rule.periods {
                let mut lower = (from - period.duration - period.minute).div_euclid(DAY) + 1;
                while let Some(day) = period.next_day(rule.first_day, lower) {
                    lower = day + 1;
                    let future = day * DAY + period.minute >= until;
                    if future && remaining == 0 {
                        continue 'rules;
                    }
                    if reserved.contains(&(rule.id.as_str(), day)) {
                        continue;
                    }
                    blocks.push(rule.occurrence(period, day));
                    if future {
                        remaining -= 1;
                    }
                }
            }
        }
        blocks
    }

    pub fn repeats_in(&self, from: i64, until: i64) -> Vec<Block> {
        self.generated(from, until, 0)
    }

    pub fn tray_repeats(&self, minute: i64) -> Vec<Block> {
        // Keep a successor for an open tray crossing a start between scheduler checks.
        self.generated(minute, minute + 1, 2)
    }

    pub(super) fn elapsed(&self, since: Option<i64>, minute: i64) -> Vec<Block> {
        let mut additions = self.repeats_in(since.unwrap_or(FIRST_MINUTE), minute);
        additions.retain(|block| block.end <= minute);
        additions
    }

    pub(super) fn materialize_history(&mut self, minute: i64) {
        self.blocks.extend(self.elapsed(None, minute));
    }
}
impl Schedule {
    pub(crate) fn series_for_activity(&self, id: &str) -> Vec<String> {
        self.series
            .iter()
            .filter(|r| r.template.activity_id == id)
            .map(|r| r.id.clone())
            .collect()
    }
    pub fn remove_block(&mut self, block: &Block) {
        self.blocks.retain(|b| b.id != block.id);
        if let (Some(id), Some(day)) = (&block.profile.series_id, block.profile.original_day) {
            if let Some(rule) = self.series.iter_mut().find(|s| &s.id == id) {
                if !rule.deleted_days.contains(&day) {
                    rule.deleted_days.push(day)
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn period_valid_respects_first_day_and_cyclic_gap() {
        let mut p = Period {
            unit: Unit::Weeks,
            interval: 2,
            weekdays: vec![0, 6],
            anchor_day: 10,
            from_day: 10,
            until_day: None,
            minute: 540,
            duration: 6 * DAY,
        };
        assert!(p.valid(0));
        assert!(!p.valid(1));
        p.weekdays = vec![0, 1];
        p.duration = 2 * DAY;
        assert!(p.valid(1));
    }
}
