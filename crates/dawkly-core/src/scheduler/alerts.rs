use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Local, Utc};

use super::{local_minute, resolve_wall, settings, Settings};
use crate::calendar::DAY;
use crate::{
    workspace::{AlertMode, Workspace},
    WINDOWS_DEFAULT,
};

pub(super) const GRACE: i64 = 120;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Kind {
    Start,
    End,
    Before,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Self::Start => "Starting",
            Self::End => "Finished",
            Self::Before => "Coming up",
        }
    }
}

pub(super) struct Occurrence {
    pub(super) key: String,
    pub(super) deadline: i64,
    pub(super) useful_until: i64,
    pub(super) kind: Kind,
    pub(super) popup: bool,
    pub(super) sound: Option<String>,
    pub(super) name: String,
}

pub struct Delivery {
    pub popup: Option<String>,
    pub toast_sound: bool,
    pub sound: Option<String>,
    pub volume: u8,
    pub count: usize,
}

// Calendar minutes intentionally store the local wall clock as a naive date/time.
fn nominal(minute: i64) -> Option<chrono::NaiveDateTime> {
    DateTime::<Utc>::from_timestamp(minute.checked_mul(60)?, 0).map(|instant| instant.naive_utc())
}

pub(super) fn occurrences(
    workspace: &Workspace,
    clock: DateTime<Local>,
    settings: &Settings,
) -> Vec<Occurrence> {
    let minutes = local_minute(clock);
    let names: HashMap<_, _> = workspace
        .schedule
        .activities
        .iter()
        .map(|activity| (activity.id.as_str(), activity.name.as_str()))
        .collect();
    let mut result = Vec::new();
    let lead = i64::from(settings.advance_minutes.clamp(1, 120));
    let generated = workspace
        .schedule
        .repeats_in(minutes - 2 * DAY - 1, minutes + 2 * DAY + 1);
    for block in workspace.schedule.blocks.iter().chain(&generated) {
        if block.end < minutes - 2 * DAY || block.start > minutes + 2 * DAY {
            continue;
        }
        let (Some(start), Some(end), Some(name)) = (
            nominal(block.start).and_then(|time| resolve_wall(&Local, time)),
            nominal(block.end).and_then(|time| resolve_wall(&Local, time)),
            block
                .profile
                .title
                .as_deref()
                .or_else(|| names.get(block.activity_id.as_str()).copied()),
        ) else {
            continue;
        };
        if end <= start {
            continue;
        }
        let alerts = block.alerts();
        for (kind, deadline, useful_until, boundary, advance, mode, defaults) in [
            (
                Kind::Start,
                start,
                end,
                block.start,
                0,
                alerts.map(|a| &a.start),
                &settings.reminder_defaults.start,
            ),
            (
                Kind::End,
                end,
                end + GRACE + 1,
                block.end,
                0,
                alerts.map(|a| &a.end),
                &settings.reminder_defaults.end,
            ),
            (
                Kind::Before,
                start - lead * 60,
                start,
                block.start,
                lead,
                alerts.map(|a| &a.before),
                &settings.reminder_defaults.before,
            ),
        ] {
            let mode = match mode {
                None | Some(AlertMode::Default) => &defaults.mode,
                Some(mode) => mode,
            };
            let sound = alerts
                .map(|alert| alert.sound.as_str())
                .filter(|sound| *sound != "default")
                .unwrap_or(&defaults.sound);
            let popup = matches!(mode, AlertMode::Popup | AlertMode::Both);
            let sound = (matches!(mode, AlertMode::Sound | AlertMode::Both) && sound != "silent")
                .then(|| sound.to_string());
            if !popup && sound.is_none() {
                continue;
            }
            result.push(Occurrence {
                key: format!(
                    "{}:{kind_id}:{boundary}:{advance}",
                    block.id,
                    kind_id = kind as u8
                ),
                deadline,
                useful_until,
                kind,
                popup,
                sound,
                name: name.to_string(),
            });
        }
    }
    result
}

pub fn newly_past(before: &Workspace, after: &Workspace, clock: DateTime<Local>) -> Vec<String> {
    let before = occurrences(before, clock, &settings(before));
    let keys: HashSet<_> = before.iter().map(|event| event.key.as_str()).collect();
    occurrences(after, clock, &settings(after))
        .into_iter()
        .filter(|event| event.deadline <= clock.timestamp() && !keys.contains(event.key.as_str()))
        .map(|event| event.key)
        .collect()
}

pub(super) fn deliver(
    due: Vec<Occurrence>,
    claimed: Vec<bool>,
    timestamp: i64,
    reminder_volume: u8,
) -> Vec<Delivery> {
    let mut deliveries = Vec::new();
    let due: Vec<_> = due
        .into_iter()
        .zip(claimed)
        .filter_map(|(event, fresh)| (fresh && timestamp < event.useful_until).then_some(event))
        .collect();
    for simultaneous in due.chunk_by(|a, b| a.deadline == b.deadline) {
        let sound = simultaneous
            .iter()
            .filter_map(|event| event.sound.as_deref())
            .find(|sound| *sound == WINDOWS_DEFAULT || reminder_volume > 0);
        let mut titles = simultaneous
            .iter()
            .filter(|event| event.popup)
            .map(|event| format!("{} · {}", event.kind.label(), event.name));
        let body: Vec<_> = titles.by_ref().take(3).collect();
        let toast_plays_sound = !body.is_empty() && sound == Some(WINDOWS_DEFAULT);
        let popup = if !body.is_empty() {
            let more = titles.count();
            let body = if more == 0 {
                body.join("\n")
            } else {
                format!("{}\n+{more} more", body.join("\n"))
            };

            Some(body)
        } else {
            None
        };
        deliveries.push(Delivery {
            popup,
            toast_sound: toast_plays_sound,
            sound: sound.filter(|_| !toast_plays_sound).map(str::to_owned),
            volume: reminder_volume,
            count: simultaneous.len(),
        });
    }
    deliveries
}
