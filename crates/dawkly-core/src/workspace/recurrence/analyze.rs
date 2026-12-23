//! Infer repeat schedules from independent blocks, including explicit plans, in local wall time.
mod breaks;
mod patterns;

use super::{Block, RepeatRule, Schedule, Unit, DAY};
#[cfg(test)]
use crate::workspace::Activity;
use patterns::{detect, identity, WINDOW};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Suggestion<'a> {
    pub kind: SuggestionKind,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub days: Option<i64>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weekdays: Vec<i64>,
    pub activity_id: &'a str,
    pub evidence: [&'a Block; 2],
}
#[derive(Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SuggestionKind {
    Repeat,
    Break,
}

impl Suggestion<'_> {
    pub fn settings(&self, schedule: &Schedule) -> super::RepeatSettings {
        let mut r = schedule.repeat_settings(self.evidence[1]);
        let step = self.days.unwrap_or(7);
        if step % 7 == 0 {
            r.interval = step / 7;
            if !self.weekdays.is_empty() {
                r.weekdays.clone_from(&self.weekdays);
            }
        } else {
            r.unit = Unit::Days;
            r.interval = step;
        }
        r
    }
}
impl Schedule {
    pub fn analyze(&self, now: i64) -> Vec<Suggestion<'_>> {
        self.analyze_week(now, 1, now)
    }
    pub fn analyze_week(&self, now: i64, first_day: i64, week: i64) -> Vec<Suggestion<'_>> {
        // Include the next seven calendar days across a week boundary, and
        // the whole displayed week when planning further ahead.
        let until = (week.max(now).div_euclid(DAY) + 7) * DAY;
        let mut result = vec![];
        for rule in &self.series {
            if let Some(evidence) = rule.recently_moved(&self.blocks, now, until) {
                result.push(Suggestion {
                    kind: SuggestionKind::Break,
                    days: None,
                    weekdays: vec![],
                    activity_id: &rule.template.activity_id,
                    evidence,
                });
            }
        }
        let mut active: BTreeMap<_, Vec<&RepeatRule>> = BTreeMap::new();
        for rule in &self.series {
            active
                .entry(identity(&rule.template))
                .or_default()
                .push(rule);
        }
        let mut slots: BTreeMap<_, Vec<&Block>> = BTreeMap::new();
        for b in self.blocks.iter().filter(|b| {
            !b.standalone()
                && b.start >= now - WINDOW * DAY
                && b.start < until
                && b.profile.series_id.is_none()
        }) {
            slots
                .entry((identity(b), b.start.rem_euclid(DAY)))
                .or_default()
                .push(b);
        }
        for ((key, _), mut blocks) in slots {
            if blocks.len() < 2 {
                continue;
            }
            blocks.sort_by_key(|b| (b.start, &b.id));
            blocks.dedup_by_key(|b| b.start);
            if let Some(rules) = active.get(&key) {
                blocks.retain(|b| !rules.iter().any(|rule| rule.covers(b, now)));
            }
            // Anchor each slot independently so a plan for one activity
            // cannot displace the history of another. The latest manual
            // occurrence becomes the source, so saving continues after it.
            let Some(last) = blocks.last() else { continue };
            let since = now.max(last.start) - WINDOW * DAY;
            let first = blocks.partition_point(|b| b.start <= since);
            for p in detect(&blocks[first..], now, first_day) {
                let latest = p.hits[p.hits.len() - 1];
                result.push(Suggestion {
                    kind: SuggestionKind::Repeat,
                    activity_id: &latest.activity_id,
                    evidence: [p.hits[p.hits.len() - 2], latest],
                    days: (p.step != 7).then_some(p.step),
                    weekdays: if p.weekdays.len() > 1 {
                        p.weekdays
                    } else {
                        vec![]
                    },
                });
            }
        }
        result.sort_by_key(|s| std::cmp::Reverse(s.evidence[1].start));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const AT: i64 = 540;

    fn activity(id: &str, name: &str) -> Activity {
        Activity {
            id: id.into(),
            name: name.into(),
            color: "#347660".into(),
            profile: Default::default(),
        }
    }

    fn history(days: &[i64]) -> Schedule {
        let mut s = Schedule::default();
        let a = activity("p", "Practice");
        s.activities.push(a.clone());
        for &d in days {
            let start = d * DAY + AT;
            s.put(Block::for_activity(
                format!("b{d}"),
                &a,
                start,
                start + 45,
            ));
        }
        s
    }

    #[test]
    fn every_observable_interval_previews_and_saves_the_same_dates() {
        let now = 20 * DAY + AT + 60;
        for gap in 1..=20 {
            let mut schedule =
                history(&(0..=20).filter(|d| (20 - d) % gap == 0).collect::<Vec<_>>());
            let suggestions = schedule.analyze(now);
            assert_eq!(suggestions.len(), 1);
            let s = &suggestions[0];
            let settings = s.settings(&schedule);
            let start = s.evidence[1].start;
            let plan = schedule
                .plan_repeat(s.evidence[1], settings, 1, now, true)
                .unwrap();
            let expected: Vec<_> = (1..=3).map(|n| start + gap * n * DAY).collect();
            assert_eq!(plan.starts, expected, "gap {gap}");
            schedule.save_repeat(plan, || "rule".into());
            assert_eq!(
                schedule
                    .repeats_in(now, expected[2] + DAY)
                    .iter()
                    .map(|b| b.start)
                    .collect::<Vec<_>>(),
                expected
            );
            assert!(schedule.analyze(now).is_empty());
        }
    }

    #[test]
    fn compares_weekday_sets_with_interval_and_tolerates_a_missed_date() {
        for (days, step, weekdays) in [
            (vec![4, 6, 8, 11, 13, 15, 18, 20, 22], 7, vec![1, 3, 5]),
            (
                vec![4, 5, 6, 7, 8, 11, 12, 13, 14, 15, 18, 19, 20, 21, 22],
                7,
                vec![1, 2, 3, 4, 5],
            ),
            (vec![2, 3, 9, 10, 16, 17], 7, vec![6, 0]),
            (vec![4, 6, 18, 20], 14, vec![1, 3]),
            (vec![2, 5, 8, 14, 17, 20], 3, vec![]),
            (vec![8, 9, 10, 11, 13, 14, 15], 1, vec![]),
            (vec![1, 16, 17, 18, 19, 20], 1, vec![]),
        ] {
            let schedule = history(&days);
            let now = days.last().unwrap() * DAY + AT + 60;
            let suggestions = schedule.analyze(now);
            let s = &suggestions[0];
            assert_eq!(s.days.unwrap_or(7), step, "{days:?}");
            assert_eq!(s.weekdays, weekdays, "{days:?}");
        }
    }

    #[test]
    fn alternate_weeks_use_the_configured_week_boundary() {
        let schedule = history(&[3, 4, 17, 18]);
        let now = 18 * DAY + AT + 60;
        for (first, expected) in [
            (0, vec![vec![31, 32, 45]]),
            (1, vec![vec![32, 46, 60], vec![31, 45, 59]]),
        ] {
            let dates = schedule
                .analyze_week(now, first, now)
                .iter()
                .map(|s| {
                    schedule
                        .plan_repeat(s.evidence[1], s.settings(&schedule), first, now, true)
                        .unwrap()
                        .starts
                        .iter()
                        .map(|t| t / DAY)
                        .collect::<Vec<_>>()
                })
                .collect::<Vec<_>>();
            assert_eq!(dates, expected);
        }
    }

    #[test]
    fn planning_across_a_week_boundary_or_in_a_later_week() {
        let now = 3 * DAY + 480;
        let s = history(&[3, 4, 5]);
        assert_eq!(s.analyze(now)[0].days, Some(1));
        let later = history(&[18, 19, 20]);
        assert!(later.analyze(now).is_empty());
        assert_eq!(later.analyze_week(now, 1, 18 * DAY)[0].days, Some(1));
    }
    #[test]
    fn stale_distant_duplicate_and_unrelated_slots_are_not_patterns() {
        let now = 21 * DAY + AT + 60;
        for days in [&[0, 21][..], &[1, 2, 3], &[4, 8, 13], &[20, 28], &[21, 28]] {
            assert!(history(days).analyze(now).is_empty(), "{days:?}");
        }
        let mut s = history(&[19, 20, 21]);
        let other = activity("other", "Study");
        s.activities.push(other.clone());
        s.blocks[0].activity_id = other.id;
        s.blocks[1].start += 15;
        let mut copy = s.blocks[2].clone();
        copy.id = "duplicate".into();
        s.put(copy);
        assert!(s.analyze(now).is_empty());
    }
}

#[test]
fn planned_three_days_continue_after_the_last_manual_block() {
    let now = 5 * DAY + 503;
    let mut s = Schedule::default();
    let routine = Activity {
        id: "r".into(),
        name: "Routine".into(),
        color: "#347660".into(),
        profile: Default::default(),
    };
    s.activities.push(routine.clone());
    for (i, (day, minute)) in [(5, 105), (5, 840), (6, 105), (6, 840), (7, 840), (8, 810)]
        .into_iter()
        .enumerate()
    {
        let start = day * DAY + minute;
        s.put(Block::for_activity(
            format!("b{i}"),
            &routine,
            start,
            start + 405,
        ));
    }
    let original = s.blocks.clone();
    let suggestions = s.analyze(now);
    let daily = suggestions
        .iter()
        .find(|s| s.evidence[1].start == 7 * DAY + 840)
        .expect("missing 14:00 pattern");
    assert_eq!(daily.days, Some(1));
    let plan = s
        .plan_repeat(daily.evidence[1], daily.settings(&s), 1, now, true)
        .unwrap();
    assert_eq!(plan.starts, [8, 9, 10].map(|d| d * DAY + 840));
    s.save_repeat(plan, || "planned".into());
    assert_eq!(s.blocks, original);
    assert_eq!(
        s.repeats_in(now, 9 * DAY)
            .iter()
            .map(|b| b.start)
            .collect::<Vec<_>>(),
        [8 * DAY + 840]
    );
    assert!(!s
        .analyze(now)
        .iter()
        .any(|s| s.evidence[1].start.rem_euclid(DAY) == 840));
}

#[test]
fn break_needs_both_latest_scheduled_slots_moved() {
    for (unit, interval, weekdays) in [
        (Unit::Days, 1, vec![]),
        (Unit::Days, 3, vec![]),
        (Unit::Weeks, 1, vec![1]),
        (Unit::Weeks, 1, vec![1, 3, 5]),
        (Unit::Weeks, 2, vec![1]),
    ] {
        let mut schedule = Schedule::default();
        let study = Activity {
            id: "s".into(),
            name: "Study".into(),
            color: "#347660".into(),
            profile: Default::default(),
        };
        schedule.activities.push(study.clone());
        let b = Block::for_activity("a".into(), &study, 4 * DAY + 540, 4 * DAY + 600);
        let mut r = schedule.repeat_settings(&b);
        r.unit = unit;
        r.interval = interval;
        r.weekdays = weekdays;
        let plan = schedule.plan_repeat(&b, r, 1, 0, true).unwrap();
        let starts = plan.starts.clone();
        schedule.save_repeat(plan, || "series".into());
        let now = starts[2] + 240;
        let slots = schedule.repeats_in(0, now);
        assert_eq!(slots.len(), 3);
        assert!(schedule.analyze(now).is_empty());
        schedule.put(slots[0].shifted(30));
        schedule.put(slots[1].shifted(15));
        assert!(schedule.analyze(now).is_empty());
        let mut unchanged = slots[2].clone();
        unchanged.end += 15;
        schedule.put(unchanged);
        assert!(schedule.analyze(now).is_empty());
        schedule.put(slots[2].shifted(30));
        let hints = schedule.analyze(now);
        assert_eq!(hints.len(), 1);
        assert!(matches!(hints[0].kind, SuggestionKind::Break));
        assert!(schedule
            .analyze(starts[2] + interval * if unit == Unit::Weeks { 7 } else { 1 } * DAY + 240)
            .is_empty());
    }
}

#[test]
fn analyze_planned_consecutive_moves_before_they_elapse() {
    let now = 5 * DAY + 583;
    for (minute, shifts) in [(105, vec![-75, 90]), (840, vec![-15, 150, 90])] {
        let mut s = Schedule::default();
        let routine = Activity {
            id: "r".into(),
            name: "Routine".into(),
            color: "#b4632e".into(),
            profile: Default::default(),
        };
        s.activities.push(routine.clone());
        let start = 7 * DAY + minute;
        let b = Block::for_activity("a".into(), &routine, start, start + 405);
        let mut settings = s.repeat_settings(&b);
        settings.unit = Unit::Days;
        settings.weekdays.clear();
        let plan = s.plan_repeat(&b, settings, 1, now, true).unwrap();
        s.save_repeat(plan, || "series".into());
        let slots = s.repeats_in(8 * DAY, 11 * DAY);
        assert_eq!(slots.len(), 3);
        s.put(slots[0].shifted(shifts[0]));
        assert!(s.analyze_week(now, 1, 4 * DAY).is_empty());
        if shifts.len() == 3 {
            s.put(slots[2].shifted(shifts[2]));
            assert!(s.analyze_week(now, 1, 4 * DAY).is_empty());
        }
        s.put(slots[1].shifted(shifts[1]));
        let hints = s.analyze_week(now, 1, 4 * DAY);
        assert_eq!(hints.len(), 1);
        assert!(matches!(hints[0].kind, SuggestionKind::Break));
        assert_eq!(
            hints[0].evidence[1].profile.original_start,
            Some(slots[shifts.len() - 1].start)
        );
    }
}
