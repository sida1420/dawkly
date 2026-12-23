//! Range exchange copies occurrences, never the underlying repeat rules or local IDs.
use crate::{
    activity::name_key,
    calendar::{DAY, WEEK},
    workspace::{
        backup,
        recurrence::{FIRST_MINUTE, LAST_MINUTE},
        Activity, Block, Schedule,
    },
};
use chrono::{DateTime, NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    path::Path,
};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
#[derive(Serialize, Deserialize)]
pub struct RangeFile {
    format: String,
    version: u32,
    from: String,
    through: String,
    blocks: Vec<Entry>,
}
#[derive(Serialize, Deserialize)]
struct Entry {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    standalone: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    icon: Option<String>,
    activity: String,
    color: String,
    description: String,
    start: String,
    end: String,
    #[serde(
        default,
        deserialize_with = "read_note",
        skip_serializing_if = "Option::is_none"
    )]
    note: Option<String>,
}
fn read_note<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}
pub struct ImportPlan {
    pub schedule: Schedule,
    pub added: usize,
    pub skipped: usize,
}
pub struct WeekCopy {
    pub blocks: Vec<Block>,
    pub skipped: usize,
}

fn day_number(s: &str) -> Result<i64> {
    let date = NaiveDate::parse_from_str(s, "%Y-%m-%d")?;
    if s.len() != 10 || s.starts_with("0000") || date.to_string() != s {
        return Err("Invalid date".into());
    }
    let epoch = NaiveDate::from_ymd_opt(1970, 1, 1).ok_or("Invalid epoch")?;
    Ok((date - epoch).num_days())
}
fn stamp(m: i64) -> Result<String> {
    let date = DateTime::from_timestamp(m.checked_mul(60).ok_or("Invalid time")?, 0)
        .ok_or("Invalid time")?;
    Ok(date.format("%Y-%m-%dT%H:%M").to_string())
}
fn local_minute(s: &str) -> Result<i64> {
    let minute = NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M")?
        .and_utc()
        .timestamp()
        .div_euclid(60);
    if stamp(minute)? != s {
        return Err("Invalid timestamp".into());
    }
    Ok(minute)
}
impl RangeFile {
    pub fn write(&self, path: &Path) -> Result<()> {
        backup::check_file(path, "json")?;
        let bytes = serde_json::to_vec_pretty(self)?;
        backup::check_range_size(bytes.len() as u64)?;
        backup::write_file(path, |f| Ok(f.write_all(&bytes)?))
    }
}
type ParsedImportBlock = (Entry, String, i64, i64);
type ParsedImportBlocks = (Vec<ParsedImportBlock>, HashSet<i64>);

fn parse_import_blocks(blocks: Vec<Entry>, from: i64, through: i64) -> Result<ParsedImportBlocks> {
    let mut incoming = Vec::with_capacity(blocks.len());
    let mut days = HashSet::new();
    for (i, mut entry) in blocks.into_iter().enumerate() {
        if entry.activity.trim().len() != entry.activity.len() {
            entry.activity = entry.activity.trim().to_owned();
        }
        let start = local_minute(&entry.start)?;
        let end = local_minute(&entry.end)?;
        let name = name_key(&entry.activity);
        if start >= end
            || start < FIRST_MINUTE
            || end > LAST_MINUTE
            || end <= from * DAY
            || start >= (through + 1) * DAY
            || name.is_empty()
            || entry
                .icon
                .as_deref()
                .is_some_and(|s| !entry.standalone || !crate::workspace::valid_icon(s))
            || entry.activity.encode_utf16().count() > 60
            || entry.description.encode_utf16().count() > 500
            || !crate::workspace::valid_color(&entry.color)
        {
            return Err(format!("Invalid block {}. No blocks imported.", i + 1).into());
        }
        days.insert(start.div_euclid(DAY));
        incoming.push((entry, name, start, end));
    }
    Ok((incoming, days))
}

impl Schedule {
    pub fn export_range(&self, from: i64, through: i64, notes: bool) -> Result<RangeFile> {
        if from > through || from < FIRST_MINUTE.div_euclid(DAY) || through > LAST_MINUTE / DAY {
            return Err("Invalid date range.".into());
        }
        let names: HashMap<_, _> = self.activities.iter().map(|a| (&a.id, &a.name)).collect();
        let mut blocks = vec![];
        for b in self.resolve_window(from * DAY, (through + 1) * DAY) {
            blocks.push(Entry {
                standalone: b.standalone(),
                icon: b.profile.icon,
                activity: b
                    .profile
                    .title
                    .as_ref()
                    .or_else(|| names.get(&b.activity_id).copied())
                    .ok_or("Missing activity.")?
                    .to_string(),
                color: b.color,
                description: b.profile.description.unwrap_or_default(),
                start: stamp(b.start)?,
                end: stamp(b.end)?,
                note: b.profile.note.filter(|n| notes && !n.is_empty()),
            });
        }
        Ok(RangeFile {
            format: "Dawkly range".into(),
            version: 1,
            from: stamp(from * DAY)?[..10].into(),
            through: stamp(through * DAY)?[..10].into(),
            blocks,
        })
    }
    pub fn plan_import(&self, json: &str, mut id: impl FnMut() -> String) -> Result<ImportPlan> {
        backup::check_range_size(json.len() as u64)?;
        let file: RangeFile = serde_json::from_str(json)?;
        if file.format != "Dawkly range" || file.version != 1 {
            return Err("Choose a Dawkly range file (version 1).".into());
        }
        let from = day_number(&file.from)?;
        let through = day_number(&file.through)?;
        if through < from {
            return Err("Invalid date range.".into());
        }
        let (incoming, days) = parse_import_blocks(file.blocks, from, through)?;
        let mut schedule = self.clone();
        let names: HashMap<_, _> = self
            .activities
            .iter()
            .map(|a| (&a.id, name_key(&a.name)))
            .collect();
        let mut library: HashMap<_, _> = self
            .activities
            .iter()
            .enumerate()
            .filter(|(_, a)| a.profile.removed_from_library != Some(true))
            .map(|(i, a)| (name_key(&a.name), i))
            .collect();
        let mut existing = HashSet::new();
        let mut reserve = |b: &Block| {
            if let Some(title) = &b.profile.title {
                existing.insert((name_key(title), b.start, b.end));
            } else if let Some(name) = names.get(&b.activity_id) {
                existing.insert((name.clone(), b.start, b.end));
            }
        };
        for b in &self.blocks {
            reserve(b)
        }
        for day in days {
            for b in self.repeats_in(day * DAY, (day + 1) * DAY) {
                reserve(&b)
            }
        }
        let mut skipped = 0;
        let count = incoming.len();
        for (entry, name, start, end) in incoming {
            if !existing.insert((name.clone(), start, end)) {
                skipped += 1;
                continue;
            }
            let mut b = if entry.standalone {
                let mut block =
                    Block::titled(id(), entry.activity, entry.color.clone(), start, end);
                block.profile.icon = entry.icon;
                block
            } else {
                let index = *library.entry(name).or_insert_with(|| {
                    let index = schedule.activities.len();
                    schedule.activities.push(Activity {
                        id: id(),
                        name: entry.activity,
                        color: entry.color.clone(),
                        profile: Default::default(),
                    });
                    index
                });
                let a = &schedule.activities[index];
                Block::for_activity(id(), a, start, end)
            };
            b.profile.description_override =
                Some(b.profile.description.as_ref() != Some(&entry.description));
            b.profile.description = Some(entry.description);
            b.profile.note = entry.note;
            b.color = entry.color;
            schedule.blocks.push(b);
        }
        Ok(ImportPlan {
            schedule,
            added: count - skipped,
            skipped,
        })
    }
    /// The target is a calendar day number. The filter selects source days and activities.
    pub fn copy_week(
        &self,
        target_day: i64,
        include: impl Fn(&Block) -> bool,
        mut id: impl FnMut() -> String,
    ) -> WeekCopy {
        let target = target_day * DAY;
        let candidates = self.resolve_window(target - WEEK, target + WEEK);
        let key = |b: &Block| {
            (
                b.activity_id.clone(),
                b.profile.title.clone(),
                b.start,
                b.end,
            )
        };
        let mut existing: HashSet<_> = candidates
            .iter()
            .filter(|b| b.start >= target)
            .map(key)
            .collect();
        let mut blocks = vec![];
        let mut skipped = 0;
        for b in candidates {
            if b.start < target - WEEK
                || b.start >= target
                || !include(&b)
                || b.profile.series_id.is_some() && b.profile.original_start == Some(b.start)
            {
                continue;
            }
            let shifted = b.shifted(WEEK);
            if existing.insert(key(&shifted)) {
                blocks.push(shifted.independent_copy(id()));
            } else {
                skipped += 1;
            }
        }
        WeekCopy { blocks, skipped }
    }
}
