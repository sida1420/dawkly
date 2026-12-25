use crate::{
    now,
    platform::{self, tray},
    App, CloseIntent, Message,
};
use dawkly_core::calendar::DAY;
use iced::{window, Size, Task};

pub(super) fn next_local_midnight(now: chrono::DateTime<chrono::Local>) -> Option<i64> {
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

    pub(super) fn sync_insets(&self) {
        if self.integrated && self.handle != 0 {
            // SAFETY: this handler runs on the event loop owning the main HWND.
            unsafe { dawkly_frame::set_insets(self.handle as _, self.toolbar_insets()) }
        }
    }

    pub(crate) fn dismiss(&mut self) -> Task<Message> {
        self.overflow = None;
        self.tray_focus = None;
        self.mute_menu = false;
        self.mute_hover = None;
        platform::host::hide_before_destroy(std::mem::take(&mut self.popup_handle));
        self.popup.take().map(window::close).unwrap_or_default()
    }

    pub(super) fn resize_tray(&self, id: window::Id) -> Task<Message> {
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

    pub(crate) fn request_close(&mut self, intent: CloseIntent) -> Task<Message> {
        if self.session.pending {
            if !matches!(self.closing, Some(CloseIntent::Quit)) {
                self.closing = Some(intent);
            }
            return Task::none();
        }
        let intent = match self.flush_inline_before_close(intent) {
            Ok(save) => return save,
            Err(intent) => intent,
        };
        let had_window = self.handle != 0;
        let placement = platform::host::capture_placement(self.handle);
        self.cancel();
        if let CloseIntent::Tray(id) = intent {
            if self.tray.as_ref().and_then(|t| t.rect()).is_none() {
                return window::minimize(id, true);
            }
        }
        // Hide windows and remove the tray icon before SQLite metadata flushes
        // so closing/quitting feels immediate even while disk writes finish.
        platform::host::hide_before_destroy(self.handle);
        let dismiss = if matches!(intent, CloseIntent::Quit) {
            self.tray = None;
            self.dismiss()
        } else {
            Task::none()
        };
        {
            let store = self
                .session
                .store
                .lock()
                .unwrap_or_else(|e| panic!("workspace store lock poisoned: {e}"));
            platform::host::remember_captured(
                &store,
                matches!(intent, CloseIntent::Tray(_)),
                now().div_euclid(DAY),
                placement,
            );
        }
        if had_window {
            self.session.save_view(self.grid.saved_view());
        }
        match intent {
            CloseIntent::Quit => {
                self.session.cleanup_demo();
                Task::batch([dismiss, iced::exit()])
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

    fn open_main_window(&mut self) -> Task<Message> {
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
                include_bytes!("../../assets/icon.rgba").to_vec(),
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
        close.chain(open.then(|id| {
            window::run(id, move |w| {
                use iced::window::raw_window_handle::RawWindowHandle;
                let handle = match w.window_handle().map(|v| v.as_raw()) {
                    Ok(RawWindowHandle::Win32(raw)) => raw.hwnd.get(),
                    _ => 0,
                };
                Message::Handle(id, handle)
            })
        }))
    }

    fn open_tray_popup(&mut self, p: iced::Point) -> Task<Message> {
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
        open.then(move |id| {
            tray::shape(id, height, false, false).chain(tray::show(id, passive, dark))
        })
    }

    fn handle_blur(&mut self) {
        if let Some(origin) = self.gesture.take() {
            self.grid.rollback(origin, &self.session.data.schedule);
            self.finish_gesture();
        }
        self.grid.hot = None;
        if self.editor.is_none() {
            self.grid.corner = None;
        }
        self.shift = false;
        self.copy_hover = false;
        self.preview_previous();
    }

    pub(super) fn handle_lifecycle(&mut self, msg: Message) -> Task<Message> {
        match msg {
            Message::Init => {
                if !std::env::args().any(|s| s == "--no-tray") {
                    self.tray = tray::icon();
                }
                self.reload_sounds();
                let automatic = std::env::args_os().any(|a| a == "--autostart");
                let show = {
                    let store = self
                        .session
                        .store
                        .lock()
                        .unwrap_or_else(|e| panic!("workspace store lock poisoned: {e}"));
                    platform::host::show(
                        &store,
                        automatic,
                        self.tray.is_some(),
                        now().div_euclid(DAY),
                    )
                };
                if show {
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
            Message::Handle(id, handle) if self.popup == Some(id) => {
                self.popup_handle = handle;
            }
            Message::Handle(id, handle) if self.main == Some(id) => {
                self.handle = handle;
                // SAFETY: `handle` is the live main HWND just obtained from winit on the UI thread.
                // Winit owns the client surface. Keep an ordinary caption if subclassing fails.
                self.integrated =
                    unsafe { dawkly_frame::attach(handle as _, self.toolbar_insets()) };
                self.sync_caption();
                let store = self
                    .session
                    .store
                    .lock()
                    .unwrap_or_else(|e| panic!("workspace store lock poisoned: {e}"));
                platform::host::restore(&store, handle);
                return window::scale_factor(id).map(move |scale| Message::DisplayScale(id, scale));
            }
            Message::DisplayScale(id, _) if self.popup == Some(id) => {
                return tray::shape(id, self.popup_height, self.mute_menu, self.popup_anchor.1)
            }
            Message::DisplayScale(id, scale) if self.main == Some(id) => {
                self.grid.display_scale = scale;
            }
            Message::Open => return self.open_main_window(),
            Message::Popup(p) => return self.open_tray_popup(p),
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
            Message::Blur(_) => self.handle_blur(),
            _ => {}
        }
        Task::none()
    }
}
