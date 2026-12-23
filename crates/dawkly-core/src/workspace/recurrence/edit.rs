//! Plan and apply changes by original slot, even when an occurrence has moved.
use super::{Block, Period, RepeatRule, Schedule, Unit, DAY};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepeatSettings {
    pub unit: Unit,
    pub interval: i64,
    pub weekdays: Vec<i64>,
    pub minute: i64,
    pub duration: i64,
    pub until_day: Option<i64>,
}

pub struct RepeatPlan {
    pub starts: Vec<i64>,
    period: Period,
    cutoff: i64,
    now: i64,
    first_day: i64,
    source: Block,
    analyzed: bool,
}

impl RepeatRule {
    fn period_at(&self, day: i64) -> Option<&Period> {
        self.periods
            .iter()
            .find(|p| p.from_day <= day && p.until_day.is_none_or(|until| day <= until))
    }
    fn removed_on_break(&self, b: &Block, now: i64) -> bool {
        b.start > now && !self.edited(b)
    }
    fn edited(&self, b: &Block) -> bool {
        let Some(old) = b.profile.original_day.and_then(|d| self.period_at(d)) else {
            return true;
        };
        let a = &self.template;
        Some(b.start) != b.profile.original_start
            || b.end - b.start != old.duration
            || b.color != a.color
            || b.activity_id != a.activity_id
            || b.profile.title != a.profile.title
            || b.profile.icon != a.profile.icon
            || b.profile.alerts != a.profile.alerts
            || b.profile.description != a.profile.description
            || b.profile.description_override != a.profile.description_override
            || b.profile.note.as_ref().is_some_and(|s| !s.is_empty())
            || b.profile.reaction.is_some()
    }
    fn retime(&self, b: &mut Block, p: &Period, now: i64) {
        if b.start <= now {
            return;
        }
        let Some(day) = b.profile.original_day else {
            return;
        };
        let start = day * DAY + p.minute;
        if Some(b.start) == b.profile.original_start
            && self
                .period_at(day)
                .is_some_and(|old| b.end - b.start == old.duration)
        {
            b.start = start;
            b.end = start + p.duration;
        }
        b.profile.original_start = Some(start);
    }
}

fn detach(b: &mut Block) {
    b.profile.series_id = None;
    b.profile.original_start = None;
    b.profile.original_day = None;
}

impl Schedule {
    fn rule_for(&self, b: &Block) -> Option<&RepeatRule> {
        self.series
            .iter()
            .find(|r| Some(&r.id) == b.profile.series_id.as_ref())
    }
    pub fn repeat_settings(&self, source: &Block) -> RepeatSettings {
        if let Some(p) = self
            .rule_for(source)
            .and_then(|r| r.period_at(source.profile.original_day?))
        {
            return RepeatSettings {
                unit: p.unit,
                interval: p.interval,
                weekdays: p.weekdays.clone(),
                minute: p.minute,
                duration: p.duration,
                until_day: p.until_day,
            };
        }
        RepeatSettings {
            unit: Unit::Weeks,
            interval: 1,
            weekdays: vec![(source.start.div_euclid(DAY) + 4).rem_euclid(7)],
            minute: source.start.rem_euclid(DAY),
            duration: source.end - source.start,
            until_day: None,
        }
    }
    pub fn plan_repeat(
        &self,
        source: &Block,
        settings: RepeatSettings,
        first_day: i64,
        now: i64,
        analyzed: bool,
    ) -> Option<RepeatPlan> {
        if source.standalone() {
            return None;
        }
        let rule = if analyzed {
            None
        } else {
            self.rule_for(source)
        };
        let first_day = rule.map_or(first_day, |r| r.first_day);
        if !(0..=1).contains(&first_day) || !(0..DAY).contains(&settings.minute) {
            return None;
        }
        let selected = if rule.is_some() {
            source.profile.original_day?
        } else {
            source.start.div_euclid(DAY)
        };
        let today = now.div_euclid(DAY);
        let started = rule.is_some_and(|r| {
            r.matches(today)
                && r.period_at(today)
                    .is_some_and(|p| today * DAY + p.minute <= now)
        });
        let cutoff = selected.max(today + i64::from(started));
        let skip = rule.is_none() && (analyzed || source.start <= now);
        let from_day = cutoff
            .max(selected + i64::from(skip))
            .max((now - settings.minute).div_euclid(DAY) + 1);
        let mut period = Period {
            unit: settings.unit,
            interval: settings.interval,
            weekdays: if settings.unit == Unit::Days {
                vec![]
            } else {
                settings.weekdays
            },
            minute: settings.minute,
            duration: settings.duration,
            until_day: settings.until_day,
            anchor_day: selected,
            from_day,
        };
        if let Some(old) = rule
            .and_then(|r| r.period_at(selected))
            .filter(|p| p.same_cadence(&period))
        {
            period.anchor_day = old.anchor_day;
        }
        if !period.valid(first_day) {
            return None;
        }
        let mut starts = vec![];
        let mut reserved = HashSet::new();
        if let Some(rule) = rule {
            reserved.extend(rule.deleted_days.iter().copied());
            for b in self
                .blocks
                .iter()
                .filter(|b| b.profile.series_id.as_ref() == Some(&rule.id))
            {
                let day = b.profile.original_day?;
                reserved.insert(day);
                if b.start > now && period.next_day(first_day, day) == Some(day) {
                    let mut preview = b.clone();
                    rule.retime(&mut preview, &period, now);
                    starts.push(preview.start);
                }
            }
        }
        let mut lower = from_day;
        let mut ordinary = 0;
        while let Some(day) = period.next_day(first_day, lower) {
            lower = day + 1;
            if !reserved.contains(&day) {
                starts.push(day * DAY + period.minute);
                ordinary += 1;
                if ordinary == 3 {
                    break;
                }
            }
        }
        if starts.is_empty() {
            return None;
        }
        starts.sort_unstable();
        starts.truncate(3);
        Some(RepeatPlan {
            starts,
            period,
            cutoff,
            now,
            first_day,
            source: source.clone(),
            analyzed,
        })
    }
    /// Project only the affected series, using the same exception and timing
    /// rules as Save. A moved block can reserve a slot outside its actual week.
    pub fn repeat_preview(
        &self,
        plan: RepeatPlan,
        visible: &[Block],
        week: i64,
        id: impl FnMut() -> String,
    ) -> Vec<Block> {
        let mut preview = Self::default();
        if let Some(rule) = self.rule_for(&plan.source).filter(|_| !plan.analyzed) {
            preview.series.push(rule.clone());
            preview.blocks.extend(
                self.blocks
                    .iter()
                    .filter(|b| {
                        b.profile.series_id.as_ref() == Some(&rule.id)
                            && b.profile.original_day.is_some_and(|day| day >= plan.cutoff)
                    })
                    .cloned(),
            );
        }
        let cutoff = plan.cutoff;
        preview.apply_repeat(plan, id);
        let mut blocks = preview.in_range(week, week + crate::calendar::WEEK);
        blocks.retain(|b| {
            b.profile.original_day.is_some_and(|day| day >= cutoff)
                && !visible
                    .iter()
                    .any(|old| old.id == b.id && old.start == b.start && old.end == b.end)
        });
        blocks
    }
    pub fn save_repeat(&mut self, plan: RepeatPlan, id: impl FnMut() -> String) {
        if !plan.analyzed && self.rule_for(&plan.source).is_some() {
            self.materialize_history(plan.now);
        }
        self.apply_repeat(plan, id);
    }
    fn apply_repeat(&mut self, plan: RepeatPlan, mut id: impl FnMut() -> String) {
        let RepeatPlan {
            period,
            source,
            first_day,
            cutoff,
            now,
            analyzed,
            ..
        } = plan;
        let existing = (!analyzed)
            .then(|| self.rule_for(&source))
            .flatten()
            .cloned();
        let Some(old) = existing else {
            let day = source.start.div_euclid(DAY);
            let rule = RepeatRule {
                id: id(),
                first_day,
                template: source.independent_copy(source.id.clone()),
                periods: vec![period],
                deleted_days: vec![],
            };
            if !analyzed && source.start > now && rule.matches(day) {
                let mut first = rule.occurrence(&rule.periods[0], day);
                first.id = source.id;
                first.profile.note = source.profile.note;
                first.profile.reaction = source.profile.reaction;
                self.put(first);
            }
            self.series.push(rule);
            return;
        };
        let retained = |d| period.next_day(first_day, d) == Some(d);
        self.blocks.retain_mut(|b| {
            if b.profile.series_id.as_ref() != Some(&old.id) {
                return true;
            }
            let Some(day) = b.profile.original_day else {
                return true;
            };
            if day < cutoff {
                return true;
            }
            if retained(day) {
                old.retime(b, &period, now);
                return true;
            }
            if b.start > now && !old.edited(b) {
                return false;
            }
            detach(b);
            if b.id.starts_with(&format!("repeat:{}:", old.id)) {
                b.id = id();
            }
            true
        });
        let Some(rule) = self.series.iter_mut().find(|r| r.id == old.id) else {
            return;
        };
        rule.periods.retain(|p| p.from_day < cutoff);
        for p in &mut rule.periods {
            if p.until_day.is_none_or(|d| d >= cutoff) {
                p.until_day = Some(cutoff - 1);
            }
        }
        rule.deleted_days.retain(|&d| d < cutoff || retained(d));
        rule.periods.push(period);
    }
    pub fn break_removals(&self, id: &str, visible: &[Block], now: i64) -> Vec<Block> {
        let Some(rule) = self.series.iter().find(|rule| rule.id == id) else {
            return Vec::new();
        };
        visible
            .iter()
            .filter(|b| b.profile.series_id.as_deref() == Some(id) && rule.removed_on_break(b, now))
            .cloned()
            .collect()
    }

    pub fn break_repeat(&mut self, id: &str, now: i64) {
        let Some(index) = self.series.iter().position(|s| s.id == id) else {
            return;
        };
        self.materialize_history(now);
        let running = self.repeats_in(now, now + 1);
        self.blocks.extend(
            running
                .into_iter()
                .filter(|b| b.profile.series_id.as_deref() == Some(id)),
        );
        let rule = self.series.remove(index);
        self.blocks.retain_mut(|b| {
            if b.profile.series_id.as_deref() != Some(id) {
                return true;
            }
            if rule.removed_on_break(b, now) {
                return false;
            }
            detach(b);
            true
        });
    }
}
