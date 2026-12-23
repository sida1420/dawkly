//! One cancellable loop for reminder deadlines. No dependency on an open window.
use super::{Message, Session};
use chrono::Local;
use dawkly_core::{
    scheduler::{self, Prompt},
    workspace::{backup, WorkspaceState},
};
use iced::{futures::SinkExt, Task};
use std::time::{Duration, Instant};
use tokio::sync::watch;

#[derive(Clone)]
pub enum Event {
    Plan(Option<Prompt>),
    Activate(Option<i64>),
    Unmuted,
    Finished(Result<(), String>),
    Error(String),
}

pub struct Runtime {
    wake: watch::Sender<(bool, Option<i64>)>,
    pub prompt: Option<Prompt>,
    pub deferred: Option<Option<Prompt>>,
}
impl Runtime {
    pub fn start(session: &Session) -> (Self, Task<Message>) {
        let (wake, mut changes) = watch::channel((false, None::<i64>));
        let runtime = Self {
            wake,
            prompt: None,
            deferred: None,
        };
        if session.demo {
            return (runtime, Task::none());
        }
        let state = session.store.clone();
        let events = iced::stream::channel::<Event>(8, async move |mut output| {
            let mut last_backup = None::<Instant>;
            loop {
                let backup = last_backup.is_none_or(|at| at.elapsed() >= Duration::from_secs(900));
                if backup {
                    last_backup = Some(Instant::now());
                }
                let store = state.clone();
                let (muted, deadline) = *changes.borrow_and_update();
                let remaining = deadline.map(|t| t - Local::now().timestamp());
                let expired = remaining.is_some_and(|seconds| seconds <= 0);
                let muted = muted && !expired;
                if expired && output.send(Event::Unmuted).await.is_err() {
                    return;
                }
                let sender = output.clone();
                let check =
                    tokio::task::spawn_blocking(move || check(&store, muted, backup, sender)).await;
                let (wait, events) = match check {
                    Ok(Ok(result)) => result,
                    Ok(Err(e)) => (Duration::from_secs(30), vec![Event::Error(e.to_string())]),
                    Err(e) => (Duration::from_secs(30), vec![Event::Error(e.to_string())]),
                };
                for event in events {
                    if output.send(event).await.is_err() {
                        return;
                    }
                }
                let wait = match remaining {
                    Some(n) if n > 0 => wait.min(Duration::from_secs(n as u64)),
                    _ => wait,
                };
                if let Ok(Err(_)) = tokio::time::timeout(wait, changes.changed()).await {
                    return;
                }
            }
        });
        (runtime, Task::run(events, Message::Runtime))
    }
    pub fn wake(&self, muted: bool, deadline: Option<i64>) {
        self.wake.send_replace((muted, deadline));
    }
    pub fn finish(&self, session: &Session, snooze: bool) -> Task<Message> {
        let Some(prompt) = self.prompt.as_ref() else {
            return Task::none();
        };
        let target = prompt.target;
        let state = session.store.clone();
        Task::perform(
            tokio::task::spawn_blocking(move || {
                let store = state
                    .lock()
                    .map_err(|_| String::from("Workspace lock poisoned."))?;
                scheduler::finish_plan(&store, target, snooze, Local::now())
            }),
            |result| {
                Message::Runtime(Event::Finished(
                    result.unwrap_or_else(|e| Err(e.to_string())),
                ))
            },
        )
    }
}

fn check(
    state: &std::sync::Arc<WorkspaceState>,
    muted: bool,
    backup: bool,
    sender: iced::futures::channel::mpsc::Sender<Event>,
) -> Result<(Duration, Vec<Event>), String> {
    // Route toast activations back to the existing daemon even with no open window.
    let notify = |body: &str, sound, target| {
        let tx = sender.clone();
        super::platform::notify(body, sound, move || {
            drop(tx.clone().try_send(Event::Activate(target)));
        })
    };
    let now = Local::now();
    let mut events = Vec::new();
    let result = {
        let mut store = state
            .lock()
            .map_err(|_| String::from("Workspace lock poisoned."))?;
        if store.is_recovering() {
            return Ok((Duration::from_secs(30), events));
        }
        if let Err(e) = store.reconcile_history(scheduler::local_minute(now)) {
            events.push(Event::Error(e.to_string()));
        }
        scheduler::reconcile(&mut store, now, muted)
    };
    if let Some(error) = result.receipt_error {
        events.push(Event::Error(error));
    }
    for delivery in result.deliveries {
        if let Some(body) = delivery.popup {
            if let Err(e) = notify(&body, delivery.toast_sound, None) {
                events.push(Event::Error(e));
            }
        }
        if let Some(sound) = delivery.sound {
            // Resolve the clip in the worker. Playback never holds the database lock.
            let state = state.clone();
            let mut output = sender.clone();
            tokio::task::spawn_blocking(move || {
                if let Err(error) = play(&state, &sound, delivery.volume) {
                    drop(output.try_send(Event::Error(error)));
                }
            });
        }
    }
    match result.planning {
        Ok((prompt, announce)) => {
            if announce && prompt.as_ref().is_some_and(|p| !p.open) {
                if let Err(e) = notify("Plan your week", false, prompt.as_ref().map(|p| p.target)) {
                    events.push(Event::Error(e));
                }
            }
            events.push(Event::Plan(prompt));
        }
        Err(e) => events.push(Event::Error(e)),
    }
    if backup {
        if let Err(e) = backup::automatic_backup(state, now.date_naive()) {
            events.push(Event::Error(e.to_string()));
        }
    }
    Ok((result.wait, events))
}
pub fn play(store: &WorkspaceState, sound: &str, volume: u8) -> Result<(), String> {
    if sound == dawkly_core::WINDOWS_DEFAULT {
        return dawkly_audio::play_windows_default().map_err(|e| e.to_string());
    }
    let id = sound
        .strip_prefix("custom:")
        .and_then(|id| id.parse().ok())
        .ok_or("Unknown sound")?;
    let wav = store
        .lock()
        .map_err(|_| String::from("Workspace lock poisoned."))?
        .sound(id)
        .map_err(|e| e.to_string())?;
    dawkly_audio::play_sound(wav, f32::from(volume.min(100)) / 100.).map_err(|e| e.to_string())
}

#[cfg(test)]
#[path = "runtime/lifecycle_tests.rs"]
mod lifecycle_tests;
