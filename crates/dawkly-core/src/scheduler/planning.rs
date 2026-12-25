use chrono::{DateTime, Datelike, Days, Local, NaiveTime};
use serde::{Deserialize, Serialize};

use super::{local_day, resolve_wall, settings, PlanningAction, Settings};
use crate::workspace::Store;

#[derive(Clone, Serialize)]
pub struct Prompt {
    pub target: i64,
    pub can_snooze: bool,
    pub open: bool,
}

#[derive(Default, Deserialize, Serialize)]
struct PlanningState {
    announced: bool,
    handled: bool,
    snooze_until: Option<i64>,
}

pub(super) fn planning_occurrence(now: DateTime<Local>, settings: &Settings) -> Option<(i64, i64)> {
    let today = now.date_naive();
    let time = NaiveTime::parse_from_str(&settings.planning_time, "%H:%M").ok()?;
    let weekday = i64::from(today.weekday().num_days_from_sunday());
    let lag = (weekday - settings.planning_day.clamp(0, 6)).rem_euclid(7);
    let mut trigger = today.checked_sub_days(Days::new(lag as u64))?;
    if resolve_wall(&Local, trigger.and_time(time))? > now.timestamp() {
        trigger = trigger.checked_sub_days(Days::new(7))?;
    }
    let trigger_day = trigger
        .and_hms_opt(0, 0, 0)?
        .and_utc()
        .timestamp()
        .div_euclid(86400);
    let week_start = trigger_day - (trigger_day + 4 - settings.first_day.clamp(0, 6)).rem_euclid(7);
    let target = week_start + 7;
    (local_day(now) < target + 7).then_some((target, resolve_wall(&Local, trigger.and_time(time))?))
}

fn planning_key(target: i64) -> String {
    format!("planning:{target}")
}

pub(super) fn prepare_planning(
    store: &Store,
    now: DateTime<Local>,
    settings: &Settings,
    muted: bool,
) -> Result<(Option<Prompt>, bool), Box<dyn std::error::Error>> {
    if muted || settings.planning_action == PlanningAction::Off {
        return Ok((None, false));
    }
    let Some((target, triggered_at)) = planning_occurrence(now, settings) else {
        return Ok((None, false));
    };
    if store
        .metadata::<i64>("workspace-created")?
        .is_some_and(|created| triggered_at < created)
    {
        return Ok((None, false));
    }
    let key = planning_key(target);
    let mut state = store.metadata::<PlanningState>(&key)?.unwrap_or_default();
    if state.handled
        || state
            .snooze_until
            .is_some_and(|time| time > now.timestamp())
    {
        return Ok((None, false));
    }
    let deliver = !state.announced;
    if deliver {
        state.announced = true;
        store.set_metadata(&key, &state)?;
    }
    Ok((
        Some(Prompt {
            target,
            can_snooze: state.snooze_until.is_none(),
            open: deliver && settings.planning_action == PlanningAction::Open,
        }),
        deliver,
    ))
}

pub fn finish_plan(
    store: &Store,
    target: i64,
    snooze: bool,
    now: DateTime<Local>,
) -> Result<(), String> {
    if !planning_occurrence(now, &settings(&store.workspace))
        .is_some_and(|occurrence| occurrence.0 == target)
    {
        return Err("This planning reminder is no longer current.".into());
    }
    let key = planning_key(target);
    let mut state = store
        .metadata::<PlanningState>(&key)
        .map_err(|error| error.to_string())?
        .filter(|state| state.announced && !state.handled)
        .ok_or("Planning reminder is unavailable.")?;
    if snooze {
        if state.snooze_until.is_some() {
            return Err("This reminder was already snoozed.".into());
        }
        state.snooze_until = Some(now.timestamp() + 3600);
        state.announced = false;
    } else {
        state.handled = true;
    }
    store
        .set_metadata(&key, &state)
        .map_err(|error| error.to_string())?;

    Ok(())
}
