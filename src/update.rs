use super::{
    now,
    platform::{self, tray},
    runtime, snap, App, CloseIntent, Message, Panel,
};
use crate::editor::Selection;
use dawkly_core::calendar::{DAY, WEEK};
use iced::{keyboard, window, Size, Subscription, Task};
use std::{sync::Arc, time::Instant};
fn next_local_midnight(now: chrono::DateTime<chrono::Local>) -> Option<i64> {
    use chrono::{Duration, TimeZone};
    let tomorrow = now.date_naive().succ_opt()?;
    let wall = tomorrow.and_hms_opt(0, 0, 0)?;
    if let Some(instant) = chrono::Local.from_local_datetime(&wall).earliest() {
        return Some(instant.timestamp());
    }
    (1..=180)
        .find_map(|m| {
            chrono::Local
                .from_local_datetime(&(wall + Duration::minutes(m)))
                .earliest()
        })
        .map(|instant| instant.timestamp())
}

impl App {
    fn toolbar_insets(&self) -> (i32, i32) {
        if self.in_settings_view() {
            (0, 108)
        } else {
            crate::view::TOOLBAR_INSETS
        }
    }
    fn sync_insets(&self) {
        if self.integrated && self.handle != 0 {
            // SAFETY: this handler runs on the event loop owning the main HWND.
            unsafe { dawkly_frame::set_insets(self.handle as _, self.toolbar_insets()) }
        }
    }
    fn open_link(&self, url: url::Url) -> Task<Message> {
        let handle = self.handle;
        Task::perform(
            tokio::task::spawn_blocking(move || platform::links::open(handle, &url)),
            |result| match result.unwrap_or_else(|err| Err(err.to_string())) {
                Ok(()) => Message::Ignore,
                Err(e) => Message::Runtime(runtime::Event::Error(e)),
            },
        )
    }
    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            Subscription::run(tray::events),
            Subscription::run(platform::system_theme_events),
            window::close_requests().map(Message::Close),
            iced::event::listen_with(|ev, status, id| match ev {
                iced::Event::Keyboard(keyboard::Event::KeyPressed {
                    key: keyboard::Key::Named(keyboard::key::Named::Escape),
                    ..
                }) if status == iced::event::Status::Captured => Some(Message::CapturedEscape),
                iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) => {
                    Some(Message::Key(key, modifiers))
                }
                iced::Event::Keyboard(keyboard::Event::ModifiersChanged(m)) => {
                    Some(Message::Shift(m.shift()))
                }
                iced::Event::Window(window::Event::Rescaled(scale)) => {
                    Some(Message::DisplayScale(id, scale))
                }
                iced::Event::Window(window::Event::Focused) => Some(Message::Focused(id)),
                iced::Event::Window(window::Event::Unfocused) => Some(Message::Blur(id)),
                _ => None,
            }),
        ];
        if self.main.is_some() || self.popup.is_some() {
            subs.push(iced::time::every(std::time::Duration::from_secs(30)).map(|_| Message::Tick));
        }
        if self.main.is_some() && self.grid.cue.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(16)).map(Message::CueFrame),
            );
        }
        if self.overflow.is_some() {
            subs.push(
                iced::time::every(std::time::Duration::from_millis(80))
                    .map(|_| Message::CheckOverflow),
            );
        }
        Subscription::batch(subs)
    }
    pub(super) fn dismiss(&mut self) -> Task<Message> {
        self.overflow = None;
        self.tray_focus = None;
        self.mute_menu = false;
        self.mute_hover = None;
        self.popup.take().map(window::close).unwrap_or_default()
    }
    fn resize_tray(&self, id: window::Id) -> Task<Message> {
        let mut size = Size::new(platform::TRAY_WIDTH, self.popup_height);
        let (mut pos, left) = platform::popup_position(self.popup_anchor.0, size);
        if self.mute_menu {
            size.width += platform::MUTE_WIDTH;
            if left {
                pos.x -= platform::MUTE_WIDTH;
            }
        }
        Task::batch([window::resize(id, size), window::move_to(id, pos)]).chain(tray::shape(
            id,
            self.popup_height,
            self.mute_menu,
            left,
        ))
    }
    fn request_close(&mut self, intent: CloseIntent) -> Task<Message> {
        if self.session.pending {
            if !matches!(self.closing, Some(CloseIntent::Quit)) {
                self.closing = Some(intent);
            }
            return Task::none();
        }
        if self
            .editor
            .as_ref()
            .is_some_and(|e| matches!(e.panel, Panel::Note | Panel::MenuDescription))
        {
            let save = self.save_editor();
            if self.session.pending {
                self.closing = Some(intent);
                return save;
            }
        }
        platform::host::remember(
            &self.session.store.lock().unwrap(),
            self.handle,
            matches!(intent, CloseIntent::Tray(_)),
            now().div_euclid(DAY),
        );
        self.session.save_view(self.grid.saved_view());
        self.cancel();
        if let CloseIntent::Tray(id) = intent {
            if self.tray.as_ref().and_then(|t| t.rect()).is_none() {
                return window::minimize(id, true);
            }
        }
        platform::host::hide_before_destroy(self.handle);
        match intent {
            CloseIntent::Quit => {
                self.session.cleanup_demo();
                iced::exit()
            }
            CloseIntent::Tray(id) => {
                self.grid.clear_render_data();
                self.main = None;
                self.handle = 0;
                self.integrated = false;
                window::close(id)
            }
        }
    }
    fn double_click(&mut self, target: crate::timetable::ClickTarget) -> bool {
        if self
            .last
            .take()
            .is_some_and(|(prev, t)| prev == target && t.elapsed().as_millis() < 480)
        {
            return true;
        }
        self.last = Some((target, Instant::now()));
        false
    }
    fn finish_gesture(&mut self) {
        self.gesture = None;
        if let Some(prompt) = self.runtime.deferred.take() {
            self.runtime.prompt = prompt;
        }
    }
    pub fn update(&mut self, msg: Message) -> Task<Message> {
        let task = self.update_inner(msg);
        self.sync_insets();
        task
    }
    fn mutate_sound<F>(&mut self, id_str: String, deleted: bool, op: F) -> Task<Message>
    where
        F: FnOnce(
                &mut dawkly_core::workspace::Store,
                i64,
            ) -> Result<Option<dawkly_core::workspace::Workspace>, String>
            + Send
            + 'static,
    {
        let Some(id) = id_str.strip_prefix("custom:").and_then(|s| s.parse().ok()) else {
            self.error = Some("Unknown sound.".into());
            return Task::none();
        };
        let store = self.session.store.clone();
        let deleted_id = deleted.then_some(id_str);
        self.session.pending = true;
        Task::perform(
            tokio::task::spawn_blocking(move || op(&mut store.lock().unwrap(), id)),
            move |res| {
                Message::SoundMutated(deleted_id, res.unwrap_or_else(|e| Err(e.to_string())))
            },
        )
    }
    fn update_inner(&mut self, msg: Message) -> Task<Message> {
        if matches!(&msg, Message::Key(keyboard::Key::Character(c),m) if m.control() && m.shift() && c.eq_ignore_ascii_case("q"))
        {
            return self.request_close(CloseIntent::Quit);
        }
        if self.gesture.is_some()
            && matches!(
                msg,
                Message::Key(..) | Message::PlanWeek | Message::QuickCopy | Message::CopyHover(_)
            )
        {
            return Task::none();
        }
        if self.session.pending
            && !matches!(
                msg,
                Message::Quit
                    | Message::Close(_)
                    | Message::Saved(..)
                    | Message::FileDone(..)
                    | Message::SoundMutated(..)
                    | Message::Runtime(_)
                    | Message::SystemTheme(_)
                    | Message::RecreateTray
                    | Message::CueFrame(_)
                    | Message::Tick
                    | Message::Open
                    | Message::DisplayScale(..)
                    | Message::Shift(_)
                    | Message::CopyHover(_)
                    | Message::Blur(_)
            )
        {
            return Task::none();
        }
        if matches!(
            msg,
            Message::At(..)
                | Message::Link(_)
                | Message::Slot(..)
                | Message::Group(_)
                | Message::EndRuler(_)
                | Message::Drop(_)
        ) {
            self.finish_gesture();
        }
        // A command clicked during inline editing runs against the committed block.
        if matches!(
            msg,
            Message::Panel(_)
                | Message::Link(_)
                | Message::React(_)
                | Message::Duplicate
                | Message::Delete
        ) && self
            .editor
            .as_ref()
            .is_some_and(|e| e.panel == Panel::MenuDescription)
        {
            let editor = self.editor.as_mut().unwrap();
            if editor.written
                && self.grid.first_selected().is_some_and(|b| {
                    b.profile.description.as_deref().unwrap_or_default()
                        != editor.description.text()
                })
            {
                editor.after_description = Some(msg);
                return self.save_editor();
            }
            editor.panel = Panel::Menu;
        }
        if matches!(
            msg,
            Message::Group(_)
                | Message::Slot(..)
                | Message::Context(_)
                | Message::Select(..)
                | Message::CornerEdit(..)
                | Message::Drop(_)
        ) {
            if self.copy_focus {
                self.copy_focus = false;
                self.preview_previous();
            }
            self.grid.focus = None;
        }
        match msg {
            Message::Init => {
                if !std::env::args().any(|s| s == "--no-tray") {
                    self.tray = tray::icon();
                }
                self.reload_sounds();
                let automatic = std::env::args_os().any(|a| a == "--autostart");
                if platform::host::show(
                    &self.session.store.lock().unwrap(),
                    automatic,
                    self.tray.is_some(),
                    now().div_euclid(DAY),
                ) {
                    return self.update(Message::Open);
                }
            }
            Message::SystemTheme(light) => {
                if self.light != light {
                    self.light = light;
                    self.sync_caption();
                    self.grid.clear_render_data();
                }
            }
            Message::RecreateTray => {
                if !std::env::args().any(|s| s == "--no-tray") {
                    self.tray = tray::icon();
                }
            }
            Message::Handle(id, handle) if self.main == Some(id) => {
                self.handle = handle;
                // Winit owns the client surface. Keep an ordinary caption if subclassing fails.
                self.integrated =
                    unsafe { dawkly_frame::attach(handle as _, self.toolbar_insets()) };
                self.sync_caption();
                platform::host::restore(&self.session.store.lock().unwrap(), handle);
                return window::scale_factor(id).map(move |scale| Message::DisplayScale(id, scale));
            }
            Message::DisplayScale(id, _) if self.popup == Some(id) => {
                return tray::shape(id, self.popup_height, self.mute_menu, self.popup_anchor.1)
            }
            Message::DisplayScale(id, scale) if self.main == Some(id) => {
                self.grid.display_scale = scale;
            }
            Message::Open => {
                self.grid.now = now();
                let close = self.dismiss();
                if let Some(id) = self.main {
                    return close
                        .chain(window::minimize(id, false))
                        .chain(window::gain_focus(id));
                }
                let (id, open) = window::open(window::Settings {
                    position: window::Position::Centered,
                    size: Size::new(1150., 760.),
                    icon: window::icon::from_rgba(
                        include_bytes!("../assets/icon.rgba").to_vec(),
                        32,
                        32,
                    )
                    .ok(),
                    min_size: Some(Size::new(
                        dawkly_frame::MIN_WIDTH as f32,
                        dawkly_frame::MIN_HEIGHT as f32,
                    )),
                    exit_on_close_request: false,
                    ..Default::default()
                });
                self.main = Some(id);
                return close.chain(open.then(|id| {
                    window::run(id, move |w| {
                        use iced::window::raw_window_handle::RawWindowHandle;
                        let handle = match w.window_handle().map(|v| v.as_raw()) {
                            Ok(RawWindowHandle::Win32(raw)) => raw.hwnd.get(),
                            _ => 0,
                        };
                        Message::Handle(id, handle)
                    })
                }));
            }
            Message::Popup(p) => {
                if self.popup.is_some() {
                    return self.dismiss();
                }
                self.grid.now = now();
                self.popup_height = self.tray_height();
                let height = self.popup_height;
                let size = Size::new(platform::TRAY_WIDTH, height);
                let (position, left) = platform::popup_position(p, size);
                self.popup_anchor = (p, left);
                self.overflow = tray::overflow_at(p);
                let passive = self.overflow.is_some();
                let (id, open) = window::open(window::Settings {
                    position: window::Position::Specific(position),
                    size,
                    visible: false,
                    decorations: false,
                    resizable: false,
                    level: window::Level::AlwaysOnTop,
                    exit_on_close_request: false,
                    ..Default::default()
                });
                self.popup = Some(id);
                let dark = self.dark();
                return open.then(move |id| {
                    tray::shape(id, height, false, false).chain(tray::show(id, passive, dark))
                });
            }
            Message::Focused(id) => {
                if self.popup == Some(id) {
                    self.overflow = None;
                }
            }
            Message::CheckOverflow => {
                if self.overflow.is_some_and(|h| !tray::overflow_visible(h)) {
                    return self.dismiss();
                }
            }
            Message::Quit => return self.request_close(CloseIntent::Quit),
            Message::MenuSize(size) => {
                if let Some(e) = &mut self.editor {
                    e.menu_size = size;
                }
            }
            Message::MoreHover(target, inside) => {
                if let Some(e) = self
                    .editor
                    .as_mut()
                    .filter(|e| matches!(e.panel, Panel::Menu | Panel::More))
                {
                    // An overlay may receive enter before the trigger receives exit.
                    if !inside && e.more_target != Some(target) {
                        return Task::none();
                    }
                    e.more_target = inside.then_some(target);
                    e.more_delay = None;
                    if !e.reactions_open && inside != (e.panel == Panel::More) {
                        let token = Instant::now();
                        e.more_delay = Some(token);
                        return Task::perform(
                            tokio::time::sleep(std::time::Duration::from_millis(180)),
                            move |()| Message::MoreDelay(token, inside),
                        );
                    }
                }
            }
            Message::MoreDelay(token, open) => {
                if let Some(e) = self.editor.as_mut().filter(|e| e.more_delay == Some(token)) {
                    e.more_delay = None;
                    e.panel = if open { Panel::More } else { Panel::Menu };
                    e.menu_focus = None;
                    e.marked = None;
                }
            }
            Message::Panel(Panel::More)
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| matches!(e.panel, Panel::Menu | Panel::More)) =>
            {
                let e = self.editor.as_mut().unwrap();
                e.more_delay = None;
                e.panel = Panel::More;
                e.marked = None;
                e.menu_focus = None;
            }
            Message::MuteHover(hover) => {
                self.mute_hover = None;
                if hover != self.mute_menu && self.popup.is_some() && !self.muted {
                    let start = Instant::now();
                    self.mute_hover = Some(start);
                    return Task::perform(
                        tokio::time::sleep(std::time::Duration::from_millis(180)),
                        move |()| Message::ShowMute(start),
                    );
                }
            }
            Message::ShowMute(start) if self.mute_hover == Some(start) => {
                return self.update(Message::MuteMenu(!self.mute_menu))
            }
            Message::MuteMenu(v) => {
                self.mute_hover = None;
                if let Some(id) = self.popup.filter(|_| v != self.mute_menu) {
                    self.tray_focus = None;
                    self.mute_menu = v;
                    return self.resize_tray(id);
                }
            }
            Message::Mute(minutes) => {
                self.muted = minutes != 0;
                self.mute_until =
                    (minutes > 0).then(|| chrono::Local::now().timestamp() + minutes * 60);
                self.runtime.wake(self.muted, self.mute_until);
                return self.dismiss();
            }
            Message::MuteTomorrow => {
                self.muted = true;
                self.mute_until = next_local_midnight(chrono::Local::now());
                self.runtime.wake(self.muted, self.mute_until);
                return self.dismiss();
            }
            Message::Startup(on) => match platform::host::registration(Some(on)) {
                Ok(reg) => {
                    self.startup = reg.enabled;
                    self.startup_blocked = reg.blocked_by_windows;
                    self.error = None;
                }
                Err(e) => self.error = Some(e),
            },
            Message::PreviewSound(sound) => {
                let store = self.session.store.clone();
                let volume = self.session.data.preferences["reminderVolume"]
                    .as_u64()
                    .unwrap_or(60);
                return Task::perform(
                    tokio::task::spawn_blocking(move || {
                        runtime::play(&store, &sound, volume as u8)
                    }),
                    |result| match result.unwrap_or_else(|err| Err(err.to_string())) {
                        Ok(()) => Message::Ignore,
                        Err(e) => Message::Runtime(runtime::Event::Error(e)),
                    },
                );
            }
            Message::SoundRenameStart(target) => {
                if let Some(e) = &mut self.editor {
                    e.sound_rename = target;
                }
                self.error = None;
            }
            Message::SoundRenameInput(name) => {
                if let Some((_, draft)) = self
                    .editor
                    .as_mut()
                    .and_then(|e| e.sound_rename.as_mut())
                {
                    *draft = name;
                }
            }
            Message::SoundRenameCommit => {
                let Some((id_str, draft)) = self
                    .editor
                    .as_ref()
                    .and_then(|e| e.sound_rename.as_ref())
                    .cloned()
                else {
                    return Task::none();
                };
                return self.mutate_sound(id_str, false, move |s, id| {
                    s.rename_sound(id, draft)
                        .map(|()| None)
                        .map_err(|e| e.to_string())
                });
            }
            Message::SoundDelete(id_str) => {
                return self.mutate_sound(id_str, true, |s, id| {
                    s.delete_sound(id).map(Some).map_err(|e| e.to_string())
                });
            }
            Message::SoundMutated(deleted_id, result) => {
                self.session.pending = false;
                match result {
                    Ok(maybe_workspace) => {
                        if let (Some(sound_id), Some(ws)) = (deleted_id, maybe_workspace) {
                            self.session.history.scrub_sound(&sound_id);
                            for b in &mut self.clipboard {
                                if let Some(alerts) = &mut b.profile.alerts {
                                    if alerts.sound == sound_id {
                                        alerts.sound = "default".into();
                                    }
                                }
                            }
                            self.session.data = ws;
                            self.grid.refresh(&self.session.data.schedule);
                            if self
                                .editor
                                .as_ref()
                                .and_then(|e| e.sound_rename.as_ref())
                                .is_some_and(|(id, _)| id == &sound_id)
                            {
                                self.editor.as_mut().unwrap().sound_rename = None;
                            }
                        } else if let Some(e) = &mut self.editor {
                            e.sound_rename = None;
                        }
                        self.reload_sounds();
                        self.error = None;
                        if let Some(intent) = self.closing.take() {
                            return self.request_close(intent);
                        }
                    }
                    Err(error) => {
                        self.closing = None;
                        self.error = Some(error);
                    }
                }
            }
            Message::Runtime(event) => {
                use runtime::Event;
                match event {
                    Event::Activate(target) => {
                        if self.gesture.is_some() {
                            return Task::none();
                        }
                        if self.editor.is_none()
                            && !self.session.pending
                            && self
                                .runtime
                                .prompt
                                .as_ref()
                                .is_some_and(|p| Some(p.target) == target)
                        {
                            return self.update(Message::PlanWeek);
                        }
                        return self.update(Message::Open);
                    }
                    Event::Unmuted => {
                        if self
                            .mute_until
                            .is_none_or(|t| t > chrono::Local::now().timestamp())
                        {
                            return Task::none();
                        }
                        self.runtime.wake(false, None);
                        self.muted = false;
                        self.mute_until = None;
                    }
                    Event::Error(e) | Event::Finished(Err(e)) => self.error = Some(e),
                    Event::Finished(Ok(())) => {
                        if self.planning_target() {
                            self.planning = false;
                            self.copy_hover = false;
                            self.grid.preview(vec![], false);
                        }
                        self.runtime.prompt = None;
                        self.runtime.wake(self.muted, self.mute_until);
                    }
                    Event::Plan(prompt) => {
                        // A new banner changes the canvas origin. Hold it off
                        // until release, then let the user open the target week.
                        if self.gesture.is_some() {
                            self.runtime.deferred = Some(prompt);
                            return Task::none();
                        }
                        let open = prompt.as_ref().is_some_and(|p| {
                            p.open
                                && self
                                    .runtime
                                    .prompt
                                    .as_ref()
                                    .is_none_or(|old| !old.open || old.target != p.target)
                        });
                        self.runtime.prompt = prompt;
                        if open && self.editor.is_none() && !self.session.pending {
                            return self.update(Message::PlanWeek);
                        }
                    }
                }
            }
            Message::PlanWeek => {
                if let Some(p) = self.runtime.prompt.as_ref() {
                    self.planning = true;
                    self.copy_focus = false;
                    self.grid.week = p.target * DAY;
                    self.grid.refresh(&self.session.data.schedule);
                    return self.update(Message::Open);
                }
            }
            Message::FinishPlan(snooze) => return self.runtime.finish(&self.session, snooze),
            Message::Close(id) if self.main == Some(id) => {
                // Capture Shift now, before a pending write or note autosave finishes.
                let intent = if dawkly_frame::take_shift_close(self.handle as _)
                    || platform::shift_down()
                    || self.tray.is_none()
                {
                    CloseIntent::Quit
                } else {
                    CloseIntent::Tray(id)
                };
                return self.request_close(intent);
            }
            Message::Blur(id) | Message::Close(id) if self.popup == Some(id) => {
                return self.dismiss()
            }
            Message::Tick => {
                self.grid.now = now();
                if let Some(id) = self.popup {
                    let height = self.tray_height();
                    if self.popup_height != height {
                        self.popup_height = height;
                        return self.resize_tray(id);
                    }
                }
            }
            Message::LocateNow => {
                self.grid.now = now();
                self.grid.locate();
            }
            Message::CueFrame(at) => self.grid.cue = self.grid.cue.and_then(|c| c.advance(at)),

            Message::Saved(change, result) => {
                self.session.pending = false;
                match result {
                    Ok(data) => {
                        let old_first = self.session.first_day();
                        let mut selected = std::mem::take(&mut self.select_after_save);
                        if selected.is_empty() && !matches!(change, crate::session::Change::Restore)
                        {
                            selected = self
                                .grid
                                .selected
                                .iter()
                                .map(|&i| self.grid.blocks[i].id.clone())
                                .collect();
                        }
                        self.session.accept(change, Arc::unwrap_or_clone(data));
                        if old_first != self.session.first_day() {
                            self.grid.week = crate::session::week_start(
                                self.grid.week + 3 * DAY,
                                self.session.first_day(),
                            );
                        }
                        // Keep the scale stationary through timetable edits.
                        if matches!(
                            change,
                            crate::session::Change::Preferences | crate::session::Change::Restore
                        ) {
                            self.sync_caption();
                            self.grid
                                .configure(&self.session.data, self.session.current_week());
                        }
                        self.grid.snap = snap(&self.session.data);
                        self.grid.refresh(&self.session.data.schedule);
                        self.grid.selected = selected
                            .into_iter()
                            .filter_map(|id| self.grid.blocks.iter().position(|b| b.id == id))
                            .collect();
                        let panel = self.editor.as_ref().map(|e| e.panel);
                        if matches!(change, crate::session::Change::Restore) {
                            self.reload_sounds();
                            self.clipboard.clear();
                            self.archive = None;
                            self.planning = false;
                        }
                        if matches!(panel, Some(Panel::Import | Panel::Transfer)) {
                            if let Some(e) = &mut self.editor {
                                e.original_week = None;
                            }
                        }
                        if let Some(command) = self
                            .editor
                            .as_mut()
                            .and_then(|e| e.after_description.take())
                        {
                            self.runtime.wake(self.muted, self.mute_until);
                            self.editor.as_mut().unwrap().panel = Panel::Menu;
                            if let Some(intent) = self.closing.take() {
                                return self.request_close(intent);
                            }
                            return self.update(command);
                        }
                        if matches!(panel, Some(Panel::Activity | Panel::Remove)) {
                            let _ = self.open_editor(Panel::Settings, None);
                        } else if panel == Some(Panel::Settings) {
                            if self.editor.as_ref().is_some_and(|e| e.close_on_save) {
                                self.cancel();
                            } else {
                                if let Some(e) = &mut self.editor {
                                    if let Some(t) =
                                        dawkly_core::calendar::clock_minutes(&e.planning_time)
                                    {
                                        e.planning_time = self.grid.time(t);
                                    }
                                }
                                self.error = None;
                            }
                        } else if panel == Some(Panel::Reset) {
                            self.grid.viewport = Default::default();
                            let _ = self.open_editor(Panel::Settings, None);
                        } else if panel != Some(Panel::Suggestions)
                            && !matches!(change, crate::session::Change::Preferences)
                        {
                            self.close_panel();
                        } else {
                            self.error = None;
                        }
                        self.runtime.wake(self.muted, self.mute_until);
                        if let Some(intent) = self.closing.take() {
                            return self.request_close(intent);
                        }
                    }
                    Err(error) => {
                        if let Some(e) = &mut self.editor {
                            e.after_description = None;
                            e.close_on_save = false;
                        }
                        self.closing = None;
                        self.session.choice = None;
                        if self.editor.is_none() {
                            self.grid.drag_preview(None);
                        }
                        self.select_after_save.clear();
                        self.error = Some(error)
                    }
                }
            }
            Message::FileDone(result) => {
                self.session.pending = false;
                if let Some(intent) = self.closing.take() {
                    if matches!(&result, Ok(outcome) if !matches!(outcome, crate::files::Outcome::Cancel))
                    {
                        return self.request_close(intent);
                    }
                }
                match result {
                    Ok(outcome) => self.file_result(outcome),
                    Err(error) => self.error = Some(error),
                }
            }
            Message::Link(url) => {
                self.cancel();
                return self.open_link(url);
            }
            Message::TrayLink(url) => {
                return self.dismiss().chain(self.open_link(url));
            }

            Message::Folder => {
                if let Err(e) = std::process::Command::new("explorer.exe")
                    .arg(&self.session.folder)
                    .spawn()
                {
                    self.error = Some(e.to_string())
                }
            }
            Message::Hover(hot, corner) if self.editor.is_none() => {
                self.grid.hot = hot;
                self.grid.corner = corner;
                if corner.is_some()
                    || hot.is_none()
                    || self
                        .grid
                        .hovered_link
                        .as_ref()
                        .is_some_and(|l| hot.is_some_and(|c| c.0 != l.card))
                {
                    self.grid.hovered_link = None;
                }
            }
            Message::LinkHover(link) if self.editor.is_none() => {
                if link.is_some() {
                    self.grid.corner = None;
                }
                self.grid.hovered_link = link;
            }
            Message::CornerEdit(key, reaction)
                if self.editor.is_none() && key.0 < self.grid.blocks.len() =>
            {
                if !self.double_click(crate::timetable::ClickTarget::Corner(key, reaction)) {
                    return Task::none();
                }
                self.grid.slot = None;
                self.grid.selected = vec![key.0];
                self.grid.corner = (!reaction).then_some(key);
                return self.open_editor(if reaction { Panel::Emoji } else { Panel::Note }, None);
            }
            Message::File(op) => return self.pick_file(op),
            Message::HighlightChoice(i) => {
                if let Some(e) = self.editor.as_mut().filter(|e| {
                    matches!(e.panel, Panel::Details | Panel::Create)
                        && matches!(e.choice, Selection::Typing)
                }) {
                    e.marked = Some(i);
                    self.preview_choice();
                }
            }
            Message::ConfirmChoice => return self.picker_key(false, false),
            Message::Activity(key) => return self.edit_activity(key),
            Message::CommitSlider => {
                if let Some((key, value)) = self.editor.as_mut().and_then(|e| e.slider.take()) {
                    if self.session.data.preferences[key].as_u64() != Some(value as u64) {
                        return self.apply(Message::Preference(crate::Preference::Set(
                            key,
                            value.into(),
                        )));
                    }
                }
            }
            Message::Picker(input) => return self.picker_input(input),
            Message::Field(crate::editor::Field::ToggleIcons) => {
                self.field(crate::editor::Field::ToggleIcons);
                if self.editor.as_ref().is_some_and(|e| e.icons_open) {
                    return iced::widget::operation::focus("icon-search");
                }
            }
            Message::Field(field) => self.field(field),
            Message::Target(input) => self.change_target(input),
            Message::PreviewBreak(id) => {
                let panel = self.editor.as_ref().map(|e| e.panel);
                if matches!(panel, Some(Panel::Suggestions | Panel::Repeat)) {
                    if let Some(id) = id {
                        let removed = self.session.data.schedule.break_removals(
                            &id,
                            &self.grid.blocks,
                            now(),
                        );
                        self.grid.preview_break(id, removed);
                    } else if panel == Some(Panel::Repeat) {
                        self.refresh_repeat();
                    } else {
                        self.grid.preview(Vec::new(), false);
                    }
                }
            }
            Message::Suggest(id) => return self.suggest(id),
            Message::Blur(_) => {
                if let Some(origin) = self.gesture.take() {
                    self.grid.rollback(origin, &self.session.data.schedule);
                    self.finish_gesture();
                }
                self.grid.hot = None;
                self.grid.hovered_link = None;
                if self.editor.is_none() {
                    self.grid.corner = None;
                }
                self.shift = false;
                self.copy_hover = false;
                self.preview_previous();
            }
            Message::Shift(shift) => {
                self.shift = shift;
                if self.copy_focus || self.copy_hover {
                    self.preview_previous();
                }
            }
            Message::CopyHover(hover) => {
                self.copy_hover = hover && self.editor.is_none() && self.planning;
                self.preview_previous();
            }
            Message::QuickCopy if self.planning && self.editor.is_none() => {
                if !self.shift {
                    return self.open_editor(Panel::CopyWeek, None);
                }
                self.copy_focus = false;
                self.copy_hover = false;
                return self.apply(Message::QuickCopy);
            }
            Message::Planning => {
                self.cancel();
                if self.planning && self.planning_target() {
                    return self.update(Message::FinishPlan(false));
                }
                self.copy_hover = false;
                self.planning = !self.planning;
                self.copy_focus = false;
            }
            Message::PreviewWeek(week) => self.preview_week(week),
            Message::View(view) => {
                self.grid.viewport = view;
                self.grid.hovered_link = None;
            }
            Message::Week(step) => {
                self.copy_focus = false;
                self.copy_hover = false;
                self.cancel();
                self.planning = false;
                let current = self.session.current_week();
                if self.grid.scale_week != current {
                    self.grid.configure(&self.session.data, current);
                }
                self.grid.week = if step == 0 {
                    self.grid.now = now();
                    current
                } else {
                    (self.grid.week + step as i64 * WEEK)
                        .clamp(current - 5200 * WEEK, current + 5200 * WEEK)
                };
                self.grid.refresh(&self.session.data.schedule);
            }
            Message::SettingsTab(tab) => {
                if self.settings_tab != tab {
                    self.settings_tab = tab;
                    if let Some(e) = &mut self.editor {
                        e.sound_rename = None;
                    }
                    return iced::widget::operation::scroll_to(
                        "settings-page",
                        iced::widget::scrollable::AbsoluteOffset { x: 0., y: 0. },
                    );
                }
            }
            Message::ShowArchived(show) => self.show_archived = show,
            Message::LibraryQuery(query) => self.library_query = query,
            Message::Panel(Panel::Emoji)
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| matches!(e.panel, Panel::Menu | Panel::More)) =>
            {
                let e = self.editor.as_mut().unwrap();
                e.more_delay = None;
                e.reactions_open = !e.reactions_open;
                if e.reactions_open {
                    return iced::widget::operation::focus("activity");
                }
            }
            Message::Panel(panel) => return self.open_editor(panel, None),
            Message::Drop(crate::timetable::DropPlan::Create(a, b)) => {
                self.grid.selected.clear();
                self.grid.slot = None;
                return self.open_editor(Panel::Create, Some((a, b)));
            }
            Message::BeginGesture => {
                self.grid.cue = None;
                self.gesture = Some(self.grid.origin());
                self.copy_focus = false;
            }
            Message::Segment(day, action) => {
                self.grid.segment = Some(day);
                return self.update(*action);
            }
            Message::AbortGesture => {
                if let Some(origin) = self.gesture.take() {
                    self.grid.rollback(origin, &self.session.data.schedule);
                } else {
                    self.grid.drag_preview(None);
                }
                self.finish_gesture();
            }
            Message::EndRuler(view) => self.grid.viewport = view,
            Message::DragWeek(week) if self.editor.is_none() => {
                self.grid.week = week;
                self.grid.preview(vec![], false);
                self.grid.refresh(&self.session.data.schedule);
            }
            Message::Drag(plan) if self.editor.is_none() => {
                self.copy_focus = false;
                self.grid.hot = None;
                self.grid.hovered_link = None;
                self.grid.corner = None;
                self.grid.drag_preview(plan);
            }
            Message::Drop(plan) => {
                // Keep the release frame until the write finishes, even when
                // the final pointer event arrived in the same frame as release.
                self.grid.drag_preview(Some(plan.clone()));
                return self.apply(Message::Drop(plan));
            }
            Message::Group(ids) => {
                self.grid.segment = None;
                self.grid.slot = None;
                self.grid.selected = ids;
            }
            Message::Slot(at, context) => {
                self.grid.segment = None;
                self.grid.selected.clear();
                self.grid.slot = Some(at);
                self.last = None;
                if context {
                    return self.open_editor(Panel::Slot, None);
                }
            }
            Message::AddHere => {
                if let Some(t) = self.grid.slot {
                    return self.open_editor(Panel::Create, Some((t, t + 60)));
                }
            }
            Message::Copy => {
                if !self.grid.selected.is_empty() {
                    self.clipboard = self
                        .grid
                        .selected
                        .iter()
                        .map(|&i| self.grid.blocks[i].clone())
                        .collect();
                    self.cancel();
                }
            }
            Message::At(rect, action) => {
                let task = self.update(*action);
                if let Some(e) = self.editor.as_mut() {
                    e.anchor = Some(rect)
                }
                return task;
            }
            Message::Context(i) => {
                self.grid.slot = None;
                if let Some(index) = self.grid.selected.iter().position(|&n| n == i) {
                    self.grid.selected.swap(0, index);
                } else {
                    self.grid.selected = vec![i]
                }
                return self.open_editor(Panel::Menu, None);
            }
            Message::Select(i, part) => {
                self.grid.slot = None;
                self.grid.selected = vec![i];
                if self.double_click(crate::timetable::ClickTarget::Card(i, part)) {
                    use crate::timetable::CardPart;
                    if part == CardPart::Time {
                        return self.open_editor(Panel::Time, None);
                    }
                    let open = self.open_editor(Panel::Details, None);
                    return if part == CardPart::Description {
                        iced::widget::operation::focus("description")
                    } else {
                        open
                    };
                }
            }
            Message::Cancel
                if self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.reactions_open || e.hsv.is_some()) =>
            {
                let e = self.editor.as_mut().unwrap();
                e.reactions_open = false;
                e.hsv = None;
            }
            Message::Cancel if self.editor.as_ref().is_some_and(|e| e.icons_open) => {
                self.field(crate::editor::Field::ToggleIcons);
            }
            Message::Cancel if self.editor.as_ref().is_some_and(|e| e.picker.is_some()) => {
                return self.picker_input(crate::editor::datetime::Input::Cancel)
            }
            Message::Cancel => match self.editor.as_ref().map(|e| e.panel) {
                Some(Panel::Settings)
                    if self
                        .editor
                        .as_ref()
                        .is_some_and(|e| e.planning_time != self.planning_time()) =>
                {
                    let save = self.save_editor();
                    if !self.session.pending && self.error.is_none() {
                        self.cancel();
                    } else if self.session.pending {
                        if let Some(e) = &mut self.editor {
                            e.close_on_save = true;
                        }
                    }
                    return save;
                }
                Some(Panel::Activity | Panel::Remove) => {
                    return self.open_editor(Panel::Settings, None)
                }
                Some(Panel::Export) if self.editor.as_ref().is_some_and(|e| !e.from_settings) => {
                    self.cancel()
                }
                Some(Panel::Reset | Panel::Restore | Panel::Export) => {
                    return self.open_editor(Panel::Settings, None)
                }
                Some(Panel::MenuDescription) => return self.open_editor(Panel::Menu, None),

                _ => self.close_panel(),
            },
            Message::Remove(key) => {
                let _ = self.open_editor(Panel::Remove, None);
                if let Some(e) = &mut self.editor {
                    e.activity = self.session.data.schedule.activity(&key).cloned();
                }
            }
            Message::Save => return self.save_editor(),
            // Canvas already rolled a captured drag back. A text field instead
            // consumes Escape to unfocus itself, so also dismiss its own layer.
            Message::CapturedEscape => {
                if self.editor.is_some() || self.popup.is_some() {
                    return self.update(Message::Key(
                        keyboard::Key::Named(keyboard::key::Named::Escape),
                        keyboard::Modifiers::empty(),
                    ));
                }
            }
            Message::Key(key, modifiers) => {
                let window = self
                    .main
                    .filter(|_| self.handle != 0 && self.popup.is_none());
                let previous = window.map(|id| (id, self.title(id)));
                let task = self.key(key, modifiers);
                if let Some((id, old)) = previous {
                    let new = self.title(id);
                    if new != old {
                        // SAFETY: this handler runs synchronously on the live main window.
                        unsafe {
                            dawkly_frame::announce(self.handle as _, &new);
                        }
                    }
                }
                return task;
            }
            Message::History(redo) => {
                let library = self
                    .editor
                    .as_ref()
                    .is_some_and(|e| e.panel == Panel::Settings);
                if self.session.available(redo, library) {
                    return self.session.navigate(redo);
                }
            }
            Message::Delete
            | Message::Paste
            | Message::Duplicate
            | Message::React(_)
            | Message::Library(..)
            | Message::BreakRepeat(_)
            | Message::Preference(_) => return self.apply(msg),
            other => {
                if let Some(e) = &mut self.editor {
                    match other {
                        Message::Edit(action) => e.note.perform(action),
                        Message::Name(name) => {
                            e.icons_open = false;
                            e.marked = None;
                            e.emoji_page = 0;
                            e.name = name;
                            e.choice = Selection::Typing;
                            self.archive = None;
                            let choosing = matches!(e.panel, Panel::Details | Panel::Create);
                            self.preview_choice();
                            if choosing {
                                return crate::editor::picker::reveal_choice(0);
                            }
                            return Task::none();
                        }
                        Message::UseTitle | Message::CreateActivity => {
                            e.marked = None;
                            e.choice = if matches!(other, Message::CreateActivity) {
                                Selection::NewActivity
                            } else {
                                Selection::Create
                            };
                            if e.panel == Panel::Create {
                                return self.save_editor();
                            }
                            return iced::widget::operation::focus("description");
                        }
                        Message::Choose(id) => {
                            if let Some(a) = self.session.data.schedule.activity(&id) {
                                e.marked = None;
                                e.name = a.name.clone();
                                e.icon = a.profile.icon.clone();
                                e.choice = if a.profile.archived == Some(true) {
                                    Selection::Restore(id)
                                } else {
                                    Selection::Saved(id)
                                };
                                if e.panel == Panel::Create {
                                    return self.save_editor();
                                }
                                if !e.written
                                    && !self
                                        .grid
                                        .first_selected()
                                        .is_some_and(|b| b.has_custom_description())
                                {
                                    e.description = iced::widget::text_editor::Content::with_text(
                                        a.profile.description.as_deref().unwrap_or(""),
                                    );
                                }
                                return iced::widget::operation::focus("description");
                            }
                        }
                        Message::Description(s) => {
                            e.written |= s.is_edit();
                            e.description.perform(s);
                        }
                        Message::Remember(v) => e.remember = v,
                        Message::Start(v) => e.start = v,
                        Message::End(v) => e.end = v,
                        _ => {}
                    }
                    if e.panel == Panel::Repeat {
                        self.refresh_repeat();
                    }
                }
            }
        }
        Task::none()
    }
}
