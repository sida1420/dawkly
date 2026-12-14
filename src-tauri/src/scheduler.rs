use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
    time::Duration,
};

use chrono::{DateTime, Datelike, Days, Local, NaiveDateTime, NaiveTime, Offset, TimeZone, Utc};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
#[cfg(all(desktop, not(windows)))]
use tauri_plugin_notification::NotificationExt;
use tokio::sync::Notify;

use crate::{
    desktop, reminder,
    spike_log::record,
    workspace::{AlertMode, Store, Workspace, WorkspaceState},
};

const DAY: i64 = 1440;
const GRACE: i64 = 120;
const RECHECK: u64 = 30;
const PLANNING_TOAST: i32 = 1;
const PLANNING_EVENT: &str = "dawkly://planning-reminder";

#[derive(Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Settings {
    notifications: bool,
    advance_minutes: u32,
    first_day: i64,
    reminder_defaults: Defaults,
    planning_action: PlanningAction,
    planning_day: i64,
    planning_time: String,
    reminder_volume: u8,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            notifications: true,
            advance_minutes: 5,
            first_day: 1,
            reminder_defaults: Defaults::default(),
            planning_action: PlanningAction::Open,
            planning_day: 0,
            planning_time: "18:00".into(),
            reminder_volume: 60,
        }
    }
}

#[derive(Deserialize)]
#[serde(default)]
struct Defaults {
    before: EventDefault,
    start: EventDefault,
    end: EventDefault,
}

#[derive(Deserialize)]
struct EventDefault {
    mode: AlertMode,
    sound: String,
}

impl Default for Defaults {
    fn default() -> Self {
        Self {
            before: EventDefault {
                mode: AlertMode::Off,
                sound: reminder::WINDOWS_DEFAULT.into(),
            },
            start: EventDefault {
                mode: AlertMode::Both,
                sound: reminder::WINDOWS_DEFAULT.into(),
            },
            end: EventDefault {
                mode: AlertMode::Off,
                sound: reminder::WINDOWS_DEFAULT.into(),
            },
        }
    }
}

#[derive(Clone, Copy, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum PlanningAction {
    Open,
    Notification,
    Off,
}

fn settings(workspace: &Workspace) -> Settings {
    serde_json::from_value(workspace.preferences.clone()).unwrap_or_default()
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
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

struct Occurrence {
    key: String,
    deadline: i64,
    useful_until: i64,
    kind: Kind,
    popup: bool,
    sound: Option<String>,
    name: String,
}

pub fn local_day(now: DateTime<Local>) -> i64 {
    now.naive_local().and_utc().timestamp().div_euclid(86400)
}

pub fn local_minute(now: DateTime<Local>) -> i64 {
    now.naive_local().and_utc().timestamp().div_euclid(60)
}

// Calendar minutes intentionally store the local wall clock as a naive date/time.
fn nominal(minute: i64) -> Option<NaiveDateTime> {
    DateTime::<Utc>::from_timestamp(minute.checked_mul(60)?, 0).map(|instant| instant.naive_utc())
}

fn resolve_wall<T: TimeZone>(zone: &T, wall: NaiveDateTime) -> Option<i64> {
    let at = |time: NaiveDateTime| zone.from_local_datetime(&time).earliest();
    if let Some(instant) = at(wall) {
        return Some(instant.timestamp());
    }
    // A skipped wall time keeps its position inside the gap, such as 02:15 → 03:15.
    let mut before = None;
    let mut after = None;
    for hour in 1..=26 {
        let distance = chrono::TimeDelta::hours(hour);
        before = before.or_else(|| at(wall - distance));
        after = after.or_else(|| at(wall + distance));
        if before.is_some() && after.is_some() {
            break;
        }
    }
    let gap = after?.offset().fix().local_minus_utc() - before?.offset().fix().local_minus_utc();
    at(wall + chrono::TimeDelta::seconds(i64::from(gap))).map(|instant| instant.timestamp())
}

fn occurrences(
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
            names.get(block.activity_id.as_str()),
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
                name: (*name).to_string(),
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

fn planning_occurrence(now: DateTime<Local>, settings: &Settings) -> Option<(i64, i64)> {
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

fn prepare_planning(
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

#[derive(Default)]
pub struct Runtime {
    changed: Notify,
    task: Mutex<Option<tauri::async_runtime::JoinHandle<()>>>,
    prompt: Mutex<Option<Prompt>>,
}

pub fn start(app: &AppHandle) {
    let handle = app.clone();
    *app.state::<Runtime>().task.lock().unwrap() = Some(tauri::async_runtime::spawn(async move {
        let runtime = handle.state::<Runtime>();
        loop {
            let delay = reconcile(&handle);
            let _ = tokio::time::timeout(delay, runtime.changed.notified()).await;
        }
    }));
    #[cfg(all(desktop, not(windows)))]
    {
        let handle = app.clone();
        let _ = app.notification().on_action(move |action| {
            if action.action_id() == "tap"
                && action
                    .notification()
                    .is_some_and(|item| item.id() == PLANNING_TOAST)
            {
                activate_planning(&handle, None);
            }
        });
    }
}

pub fn activate_planning(app: &AppHandle, target: Option<i64>) {
    let prompt = {
        let runtime = app.state::<Runtime>();
        let mut pending = runtime.prompt.lock().unwrap();
        let Some(prompt) = pending
            .as_mut()
            .filter(|item| target.is_none_or(|date| item.target == date))
        else {
            return;
        };
        prompt.open = true;
        prompt.clone()
    };
    let _ = app.emit_to("main", PLANNING_EVENT, &prompt);
    desktop::queue_open(app, "weekly-planning");
}

pub fn wake(app: &AppHandle) {
    app.state::<Runtime>().changed.notify_one();
}

pub fn workspace_replaced(app: &AppHandle) {
    *app.state::<Runtime>().prompt.lock().unwrap() = None;
    wake(app);
}

pub fn stop(app: &AppHandle) {
    if let Some(task) = app.state::<Runtime>().task.lock().unwrap().take() {
        task.abort();
    }
}

fn reconcile(app: &AppHandle) -> Duration {
    let now = Local::now();
    let timestamp = now.timestamp();
    let muted = reminder::mute_status(app).muted;
    let tray_open = desktop::tray::popup::stays_open(app);
    let state = app.state::<WorkspaceState>();
    let mut store = state.lock().unwrap();
    if store.is_recovering() {
        return Duration::from_secs(RECHECK);
    }
    if let Err(error) = store.reconcile_history(local_minute(now)) {
        record(app, format_args!("history_save_failed error={error}"));
    }
    if tray_open {
        desktop::tray::popup::refresh_workspace(app, &store.workspace);
    }
    let config = settings(&store.workspace);
    let mut events = occurrences(&store.workspace, now, &config);
    events.sort_by_key(|event| (event.deadline, event.kind));
    let wait = events
        .iter()
        .find(|event| event.deadline > timestamp)
        .map_or(RECHECK, |event| {
            (event.deadline - timestamp).clamp(1, RECHECK as i64) as u64
        });
    let due: Vec<_> = events
        .into_iter()
        .filter(|event| event.deadline <= timestamp && event.deadline >= timestamp - GRACE)
        .collect();
    let keys: Vec<_> = due.iter().map(|event| event.key.clone()).collect();
    let claimed = if keys.is_empty() {
        Vec::new()
    } else {
        match store.claim(&keys, timestamp) {
            Ok(claimed) => claimed,
            Err(error) => {
                record(app, format_args!("scheduler_receipt_failed error={error}"));
                Vec::new()
            }
        }
    };
    let planning = prepare_planning(&store, now, &config, muted);
    drop(store);
    if config.notifications && !muted {
        let due: Vec<_> = due
            .into_iter()
            .zip(claimed)
            .filter_map(|(event, fresh)| (fresh && timestamp < event.useful_until).then_some(event))
            .collect();
        for simultaneous in due.chunk_by(|a, b| a.deadline == b.deadline) {
            let sound = simultaneous
                .iter()
                .filter_map(|event| event.sound.as_deref())
                .find(|sound| *sound == reminder::WINDOWS_DEFAULT || config.reminder_volume > 0);
            let mut titles = simultaneous
                .iter()
                .filter(|event| event.popup)
                .map(|event| format!("{} · {}", event.kind.label(), event.name));
            let body: Vec<_> = titles.by_ref().take(3).collect();
            let toast_plays_sound = !body.is_empty() && sound == Some(reminder::WINDOWS_DEFAULT);
            if !body.is_empty() {
                let more = titles.count();
                let body = if more == 0 {
                    body.join("\n")
                } else {
                    format!("{}\n+{more} more", body.join("\n"))
                };
                reminder::show_notification(app, 0, "Dawkly", body, None, toast_plays_sound);
            }
            if let Some(sound) = sound.filter(|_| !toast_plays_sound) {
                reminder::play_scheduled(app, sound, config.reminder_volume);
            }
            record(
                app,
                format_args!("activity_alert delivered={}", simultaneous.len()),
            );
        }
    }
    match planning {
        Ok((mut prompt, deliver)) => {
            let runtime = app.state::<Runtime>();
            {
                let mut pending = runtime.prompt.lock().unwrap();
                if let (Some(next), Some(previous)) = (&mut prompt, pending.as_ref()) {
                    next.open |= previous.open && previous.target == next.target;
                }
                *pending = prompt.clone();
            }
            if let Some(prompt) = prompt.filter(|_| deliver) {
                let _ = app.emit_to("main", PLANNING_EVENT, &prompt);
                if prompt.open {
                    desktop::queue_open(app, "weekly-planning");
                } else {
                    reminder::show_notification(
                        app,
                        PLANNING_TOAST,
                        "Plan your week",
                        "Open Dawkly to plan the upcoming week.".into(),
                        Some(prompt.target),
                        false,
                    );
                }
            }
        }
        Err(error) => record(app, format_args!("planning_failed error={error}")),
    }
    Duration::from_secs(wait)
}

#[tauri::command]
pub fn pending_plan(window: WebviewWindow) -> Result<Option<Prompt>, String> {
    desktop::check_main(&window)?;
    Ok(window.state::<Runtime>().prompt.lock().unwrap().clone())
}

#[tauri::command]
pub fn finish_plan(window: WebviewWindow, target: i64, snooze: bool) -> Result<(), String> {
    desktop::check_main(&window)?;
    let workspace = window.state::<WorkspaceState>();
    let store = workspace.lock().unwrap();
    let now = Local::now();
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
    *window.state::<Runtime>().prompt.lock().unwrap() = None;
    wake(window.app_handle());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{FixedOffset, MappedLocalTime, NaiveDate};
    use serde_json::json;

    #[derive(Clone)]
    struct TestEasternTime;

    impl TimeZone for TestEasternTime {
        type Offset = FixedOffset;

        fn from_offset(_: &Self::Offset) -> Self {
            Self
        }

        fn offset_from_local_date(&self, date: &NaiveDate) -> MappedLocalTime<Self::Offset> {
            self.offset_from_local_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
        }

        fn offset_from_local_datetime(
            &self,
            wall: &NaiveDateTime,
        ) -> MappedLocalTime<Self::Offset> {
            let matching = |hours| {
                let offset = FixedOffset::west_opt(hours * 3600).unwrap();
                let utc = *wall + chrono::TimeDelta::hours(i64::from(hours));
                (self.offset_from_utc_datetime(&utc) == offset).then_some(offset)
            };
            match (matching(4), matching(5)) {
                (Some(first), Some(second)) => MappedLocalTime::Ambiguous(first, second),
                (Some(offset), None) | (None, Some(offset)) => MappedLocalTime::Single(offset),
                (None, None) => MappedLocalTime::None,
            }
        }

        fn offset_from_utc_date(&self, date: &NaiveDate) -> Self::Offset {
            self.offset_from_utc_datetime(&date.and_hms_opt(0, 0, 0).unwrap())
        }

        fn offset_from_utc_datetime(&self, utc: &NaiveDateTime) -> Self::Offset {
            let spring = NaiveDate::from_ymd_opt(2026, 3, 8)
                .unwrap()
                .and_hms_opt(7, 0, 0)
                .unwrap();
            let fall = NaiveDate::from_ymd_opt(2026, 11, 1)
                .unwrap()
                .and_hms_opt(6, 0, 0)
                .unwrap();
            FixedOffset::west_opt(if (spring..fall).contains(utc) {
                4 * 3600
            } else {
                5 * 3600
            })
            .unwrap()
        }
    }

    #[test]
    fn spring_forward_keeps_minutes_and_fall_back_uses_the_earlier_occurrence() {
        let zone = TestEasternTime;
        let spring = NaiveDate::from_ymd_opt(2026, 3, 8).unwrap();
        let fall = NaiveDate::from_ymd_opt(2026, 11, 1).unwrap();
        assert_eq!(
            resolve_wall(&zone, spring.and_hms_opt(2, 30, 0).unwrap()),
            Some(spring.and_hms_opt(7, 30, 0).unwrap().and_utc().timestamp())
        );
        assert_eq!(
            resolve_wall(&zone, fall.and_hms_opt(1, 30, 0).unwrap()),
            Some(fall.and_hms_opt(5, 30, 0).unwrap().and_utc().timestamp())
        );
    }

    fn at(year: i32, month: u32, day: u32, hours: u32, minutes: u32) -> DateTime<Local> {
        Local
            .with_ymd_and_hms(year, month, day, hours, minutes, 0)
            .earliest()
            .unwrap()
    }

    fn workspace(at: DateTime<Local>) -> Workspace {
        let start = at.naive_local().and_utc().timestamp() / 60;
        serde_json::from_value(json!({
            "schedule": {
                "activities":[{"id":"a","name":"Study","color":"#428fdf"}],
                "blocks":[{"id":"b","activityId":"a","start":start,"end":start+45,"color":"#428fdf"}]
            }, "preferences": {}
        })).unwrap()
    }

    #[test]
    fn generated_alerts_keep_receipt_identity_through_history_and_follow_edits() {
        let clock = at(2026, 12, 8, 9, 0);
        let day = local_day(clock);
        let start = local_minute(clock);
        let data: Workspace = serde_json::from_value(json!({
            "schedule": {
                "activities": [{"id":"a","name":"Study","color":"#428fdf"}],
                "blocks": [],
                "series": [{
                    "id":"r", "firstDay":1, "deletedDays":[day+1],
                    "template":{"id":"seed","activityId":"a","start":start,"end":start+45,"color":"#428fdf",
                        "alerts":{"before":"popup","start":"sound","end":"both","sound":"default"}},
                    "periods":[{"unit":"days","weekdays":[],"interval":1,"anchorDay":day,"fromDay":day,
                        "untilDay":day+1,"minute":540,"duration":45}]
                }]
            }, "preferences": {}
        })).unwrap();
        let config = settings(&data);
        let events = occurrences(&data, clock, &config);
        let deadlines = |events: &[Occurrence]| {
            events
                .iter()
                .map(|e| e.deadline - clock.timestamp())
                .collect::<Vec<_>>()
        };
        assert_eq!(deadlines(&events), [0, 45 * 60, -5 * 60]);
        assert!(!events[0].popup && events[0].sound.is_some());
        assert!(events[1].popup && events[1].sound.is_some());
        assert!(events[2].popup && events[2].sound.is_none());

        let mut saved = data.clone();
        saved.schedule.blocks = saved.schedule.repeats_in(start, start + 1);
        let keys = |events: &[Occurrence]| {
            events
                .iter()
                .map(|event| event.key.clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(keys(&occurrences(&saved, clock, &config)), keys(&events));
        saved.schedule.blocks[0].start += 60;
        saved.schedule.blocks[0].end += 60;
        assert_eq!(
            deadlines(&occurrences(&saved, clock, &config)),
            [60 * 60, 105 * 60, 55 * 60]
        );
        assert!(newly_past(&data, &saved, clock).is_empty());
    }

    #[test]
    fn ordinary_start_uses_floating_minutes_and_current_defaults() {
        let clock = at(2026, 12, 8, 9, 0);
        let data = workspace(clock);
        let alerts = occurrences(&data, clock, &settings(&data));
        assert_eq!(alerts.len(), 1);
        assert_eq!(alerts[0].deadline, clock.timestamp());
        assert!(alerts[0].popup);
        assert_eq!(alerts[0].sound.as_deref(), Some(reminder::WINDOWS_DEFAULT));
        assert_eq!(alerts[0].useful_until - alerts[0].deadline, 45 * 60);
    }

    #[test]
    fn edits_skip_new_past_occurrences_and_leave_a_future_move_eligible() {
        let clock = at(2026, 12, 8, 9, 0);
        let before = workspace(clock);
        let mut after = before.clone();
        after.schedule.blocks[0].start -= 1;
        assert_eq!(newly_past(&before, &after, clock).len(), 1);
        after.schedule.blocks[0].start += 15;
        assert!(newly_past(&before, &after, clock).is_empty());
    }

    #[test]
    fn planning_catchup_keeps_the_scheduled_weeks_target() {
        let trigger = at(2026, 12, 6, 18, 0);
        let wake = at(2026, 12, 8, 8, 0);
        let config = Settings::default();
        let (target, original) = planning_occurrence(wake, &config).unwrap();
        assert_eq!(target, local_day(trigger) + 1);
        assert_eq!(original, trigger.timestamp());
        let sunday_start = Settings {
            first_day: 0,
            ..config
        };
        assert_eq!(
            planning_occurrence(wake, &sunday_start).unwrap().0,
            local_day(trigger) + 7
        );
    }
}
