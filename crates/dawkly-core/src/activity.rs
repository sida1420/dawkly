//! Saved activities and picker ranking share the same normalized identity as range import.
use crate::workspace::{Activity, Alerts, Block, Schedule};
use std::collections::HashMap;
use unicode_normalization::{char::is_combining_mark, UnicodeNormalization};

pub fn name_key(s: &str) -> String {
    s.trim().nfkc().collect::<String>().to_lowercase()
}
pub enum Choice<'a> {
    Select(&'a Activity),
    Restore(&'a Activity),
    OneOff(String),
    Create(String),
}
impl Choice<'_> {
    pub fn name(&self) -> &str {
        match self {
            Self::Select(a) | Self::Restore(a) => &a.name,
            Self::OneOff(name) | Self::Create(name) => name,
        }
    }
}
pub struct Suggestions<'a> {
    pub options: Vec<Choice<'a>>,
    pub default: Option<usize>,
}

fn one_edit(left: &str, right: &str) -> bool {
    let (mut a, mut b) = (
        left.chars().collect::<Vec<_>>(),
        right.chars().collect::<Vec<_>>(),
    );
    if a.len() > b.len() {
        std::mem::swap(&mut a, &mut b)
    }
    let extra = b.len() - a.len();
    if extra > 1 {
        return false;
    }
    let Some(i) = a.iter().zip(&b).position(|(a, b)| a != b) else {
        return extra == 1;
    };
    if extra == 1 {
        return a[i..] == b[i + 1..];
    }
    a[i + 1..] == b[i + 1..]
        || i + 1 < a.len() && a[i] == b[i + 1] && a[i + 1] == b[i] && a[i + 2..] == b[i + 2..]
}
fn tier(name: &str, q: &str, typo: bool) -> Option<u8> {
    if name == q || q.is_empty() {
        return Some(0);
    }
    if name.starts_with(q) {
        return Some(1);
    }
    let word = |c: char| c.is_alphanumeric() || is_combining_mark(c);
    if name.contains(q) {
        let prefix = name.char_indices().any(|(i, c)| {
            word(c)
                && name[..i].chars().next_back().is_none_or(|v| !word(v))
                && name[i..].starts_with(q)
        });
        return Some(if prefix { 2 } else { 3 });
    }
    if !typo {
        return None;
    }
    if one_edit(name, q) {
        return Some(4);
    }
    name.split(|c| !word(c))
        .any(|w| one_edit(w, q))
        .then_some(5)
}
#[derive(Clone, Copy, PartialEq)]
pub enum DurationScope {
    Block,
    Last,
    Default,
}

pub enum BlockChange {
    Color(String),
    Alerts(Alerts),
}
impl Default for Alerts {
    fn default() -> Self {
        Self {
            before: Default::default(),
            start: Default::default(),
            end: Default::default(),
            sound: "default".into(),
        }
    }
}
impl BlockChange {
    fn apply(&self, original: &Alerts, color: &mut String, alerts: &mut Option<Alerts>) {
        match self {
            Self::Color(value) => color.clone_from(value),
            Self::Alerts(changes) => {
                let a = alerts.get_or_insert_with(Alerts::default);
                if changes.before != original.before {
                    a.before.clone_from(&changes.before);
                }
                if changes.start != original.start {
                    a.start.clone_from(&changes.start);
                }
                if changes.end != original.end {
                    a.end.clone_from(&changes.end);
                }
                if changes.sound != original.sound {
                    a.sound.clone_from(&changes.sound);
                }
            }
        }
    }
}
impl Activity {
    pub fn suggested_duration(&self, start: i64, blocks: &[Block]) -> i64 {
        if let Some(minutes) = self.profile.default_duration {
            return minutes.into();
        }
        let suggested = i64::from(self.profile.last_duration.unwrap_or(60));
        let mut limit = i64::MAX;
        for b in blocks {
            if b.start <= start && start < b.end {
                return 60;
            }
            if b.start > start {
                limit = limit.min(b.start - start);
            }
        }
        suggested.min(limit.max(60))
    }
}
impl Schedule {
    pub fn suggestions(&self, query: &str, scores: &HashMap<String, f64>) -> Suggestions<'_> {
        let trimmed = query.trim();
        let q = name_key(trimmed);
        let typo = q.chars().count() >= 4;
        let mut matches: Vec<_> = self
            .activities
            .iter()
            .filter_map(|a| {
                if a.profile.removed_from_library == Some(true) {
                    return None;
                }
                let key = name_key(&a.name);
                if a.profile.archived == Some(true) && (q.is_empty() || q != key) {
                    return None;
                }
                Some((
                    a,
                    tier(&key, &q, typo)?,
                    scores.get(&key).copied().unwrap_or(0.),
                ))
            })
            .collect();
        matches.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| b.2.total_cmp(&a.2)));
        fn choice(a: &Activity) -> Choice<'_> {
            if a.profile.archived == Some(true) {
                Choice::Restore(a)
            } else {
                Choice::Select(a)
            }
        }
        if q.is_empty() {
            return Suggestions {
                options: matches.into_iter().map(|(a, ..)| choice(a)).collect(),
                default: None,
            };
        }
        let exact = matches.first().is_some_and(|a| a.1 == 0);
        let split = matches.partition_point(|(_, t, _)| *t <= 3);
        let weak = matches.split_off(split);
        let mut options: Vec<_> = matches.into_iter().map(|(a, ..)| choice(a)).collect();
        options.push(Choice::OneOff(trimmed.to_owned()));
        if !exact {
            options.push(Choice::Create(trimmed.to_owned()));
        }
        options.extend(weak.into_iter().map(|(a, ..)| choice(a)));
        Suggestions {
            options,
            default: Some(0),
        }
    }
    pub fn remove_saved_activity(&mut self, id: &str, now: i64) {
        for rule_id in self.series_for_activity(id) {
            self.break_repeat(&rule_id, now);
        }
        let activity = self.activities.iter().find(|a| a.id == id).cloned();
        for b in &mut self.blocks {
            if b.activity_id == id {
                b.activity_id.clear();
                if b.profile.title.is_none() {
                    if let Some(ref a) = activity {
                        b.profile.title = Some(a.name.clone());
                    }
                }
                if b.profile.icon.is_none() {
                    if let Some(ref a) = activity {
                        b.profile.icon.clone_from(&a.profile.icon);
                    }
                }
                b.profile.series_id = None;
                b.profile.original_day = None;
                b.profile.original_start = None;
            }
        }
        self.activities.retain(|a| a.id != id);
    }
    pub fn save_activity(&mut self, mut activity: Activity) -> Result<(), &'static str> {
        activity.name = activity.name.trim().to_string();
        let key = name_key(&activity.name);
        if activity.id.is_empty() || key.is_empty() || activity.name.encode_utf16().count() > 60 {
            return Err("Invalid activity name.");
        }
        if self.activities.iter().any(|a| {
            a.id != activity.id
                && a.profile.removed_from_library != Some(true)
                && name_key(&a.name) == key
        }) {
            return Err("Activity name already in use.");
        }
        if activity
            .profile
            .default_duration
            .is_some_and(|d| !(1..=crate::calendar::WEEK as u32).contains(&d))
        {
            return Err("Duration must be between 1 minute and 7 days.");
        }
        if let Some(a) = self.activities.iter_mut().find(|a| a.id == activity.id) {
            *a = activity
        } else {
            self.activities.push(activity)
        }
        Ok(())
    }
    pub fn change_block(
        &mut self,
        source: &Block,
        change: BlockChange,
        week_start: Option<i64>,
        remember: bool,
    ) {
        let original = source.profile.alerts.clone().unwrap_or_default();
        if matches!(&change,BlockChange::Alerts(a) if a==&original) {
            return;
        }
        if remember {
            if let Some(a) = self.activities.iter_mut().find(|a| {
                a.id == source.activity_id && a.profile.removed_from_library != Some(true)
            }) {
                change.apply(&original, &mut a.color, &mut a.profile.alerts);
            }
        }
        let targets = match week_start {
            Some(start) => self.resolve_window(start, start + crate::calendar::WEEK),
            None => vec![source.clone()],
        };
        for mut b in targets.into_iter().filter(|b| {
            b.id == source.id || (!source.standalone() && b.activity_id == source.activity_id)
        }) {
            change.apply(&original, &mut b.color, &mut b.profile.alerts);
            self.put(b);
        }
    }
    pub fn resize(&mut self, mut block: Block, start: i64, end: i64, scope: DurationScope) {
        if end <= start {
            return;
        }
        let duration = end - start;
        if scope == DurationScope::Default
            || scope == DurationScope::Last && duration != block.end - block.start
        {
            if let Some(a) = self
                .activities
                .iter_mut()
                .find(|a| a.id == block.activity_id && a.profile.removed_from_library != Some(true))
            {
                a.profile.last_duration = Some(duration as u32);
                if scope == DurationScope::Default {
                    a.profile.default_duration = a.profile.last_duration;
                }
            }
        }
        block.start = start;
        block.end = end;
        self.put(block);
    }
}
