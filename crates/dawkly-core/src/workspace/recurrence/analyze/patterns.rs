use std::collections::BTreeMap;

use super::{Block, RepeatRule, DAY};
use crate::activity::name_key;

pub(super) const WINDOW: i64 = 21;

impl RepeatRule {
    pub(super) fn covers(&self, b: &Block, now: i64) -> bool {
        let day = b.start.div_euclid(DAY);
        let minute = b.start.rem_euclid(DAY);
        for p in self.periods.iter().filter(|p| p.minute == minute) {
            let mut lower = (now - minute).div_euclid(DAY) + 1;
            // Both daily and weekly cadences revisit the weekday sequence within seven slots.
            for _ in 0..7 {
                let Some(d) = p.next_day(self.first_day, lower) else {
                    break;
                };
                if (d - day) % 7 == 0 {
                    return true;
                }
                lower = d + 1;
            }
        }
        false
    }
}

pub(super) fn identity(b: &Block) -> (&str, String) {
    (
        &b.activity_id,
        b.profile.title.as_deref().map(name_key).unwrap_or_default(),
    )
}

#[derive(Default)]
pub(super) struct Pattern<'a> {
    pub(super) hits: Vec<&'a Block>,
    misses: i64,
    pub(super) weekdays: Vec<i64>,
    pub(super) step: i64,
}

// At most 21 dates per slot. Group starts by their position within each
// candidate cycle. Weekly slots share a checklist only in the same week.
pub(super) fn detect<'a>(blocks: &[&'a Block], now: i64, first_day: i64) -> Vec<Pattern<'a>> {
    let day = |b: &Block| b.start.div_euclid(DAY);
    let mut best = Vec::new();
    let mut best_rank = (0, 0, 0, i64::MIN);
    if blocks.len() < 2 {
        return best;
    }
    for step in 1..=day(blocks[blocks.len() - 1]) - day(blocks[0]) {
        let mut phases: BTreeMap<i64, Vec<&Block>> = BTreeMap::new();
        for &b in blocks {
            phases
                .entry((day(b) + 4 - first_day).rem_euclid(step))
                .or_default()
                .push(b);
        }
        let weekly = step % 7 == 0;
        let mut patterns: BTreeMap<i64, Pattern> = BTreeMap::new();
        for (phase, hits) in phases {
            let latest = hits[hits.len() - 1];
            if hits.len() < 2 || latest.end + step * DAY <= now {
                continue;
            }
            // Keep the best run ending at the latest date. A distant one-off
            // must not invalidate a newer routine at the same time.
            let Some((start, misses)) = (0..hits.len() - 1)
                .map(|i| {
                    let missed = (day(latest) - day(hits[i])) / step + 1 - (hits.len() - i) as i64;
                    (i, missed)
                })
                .min_by_key(|&(i, missed)| i as i64 + missed)
            else {
                continue;
            };
            let hits = &hits[start..];
            if misses >= hits.len() as i64 - 1 {
                continue;
            }
            let group = if weekly { phase / 7 } else { phase };
            let p = patterns.entry(group).or_default();
            p.step = step;
            p.misses += misses;
            p.hits.extend_from_slice(hits);
            if weekly {
                p.weekdays.push((day(latest) + 4).rem_euclid(7));
            }
        }
        // Compare support across the whole cycle. Each missing occurrence
        // cancels one hit. On ties prefer fewer separate phases, then recency.
        let mut candidates = Vec::new();
        let mut latest = i64::MIN;
        let (mut matches, mut missed, mut phases) = (0, 0, 0);
        for mut p in patterns.into_values() {
            if p.hits.len() == 2 && blocks.len() > 2 && !weekly && step > 2 {
                continue;
            }
            p.hits.sort_by_key(|b| b.start);
            matches += p.hits.len() as i64;
            missed += p.misses;
            phases += p.weekdays.len().max(1) as i64;
            latest = latest.max(p.hits[p.hits.len() - 1].start);
            candidates.push(p);
        }
        let rank = (matches - missed, matches, -phases, latest);
        if rank > best_rank {
            best_rank = rank;
            best = candidates;
        }
    }
    best
}
