use std::{cell::Cell, mem::size_of, ptr::null_mut};

use windows_sys::{
    core::w,
    Win32::{
        Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, ScreenToClient},
        UI::{
            Input::KeyboardAndMouse::{
                GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TME_NONCLIENT,
                TRACKMOUSEEVENT, VK_SHIFT,
            },
            Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
            WindowsAndMessaging::{
                CreateWindowExW, DestroyWindow, GetClientRect, GetCursorPos, GetParent,
                GetWindowRect, IsZoomed, PostMessageW, SetWindowPos, SetWindowTextW, BM_CLICK,
                HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTTRANSPARENT, SC_CLOSE, SC_MAXIMIZE,
                SC_MINIMIZE, SC_RESTORE, SWP_NOACTIVATE, SWP_SHOWWINDOW, TITLEBARINFOEX,
                WM_ACTIVATE, WM_CANCELMODE, WM_CAPTURECHANGED, WM_ERASEBKGND, WM_KILLFOCUS,
                WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_NCHITTEST, WM_NCLBUTTONDBLCLK,
                WM_NCLBUTTONDOWN, WM_NCLBUTTONUP, WM_NCMOUSELEAVE, WM_NCMOUSEMOVE, WM_PAINT,
                WM_SETFOCUS, WM_SYSCOMMAND, WS_CHILD, WS_CLIPSIBLINGS, WS_TABSTOP,
            },
        },
    },
};

use super::{pixels, post_shift_close};
use paint::panel_proc;

mod accessibility;
mod paint;

pub const HEIGHT: i32 = 38;
pub(super) const BUTTON_WIDTH: i32 = super::WIDTH_DIP / 3;
pub(super) const BUTTONS: [u32; 3] = [HTMINBUTTON, HTMAXBUTTON, HTCLOSE];
const PANEL_SUBCLASS: usize = 1;
pub(super) const MINIMIZE_ICON: u16 = 0xe921;
pub(super) const MAXIMIZE_ICON: u16 = 0xe922;
pub(super) const RESTORE_ICON: u16 = 0xe923;
pub(super) const CLOSE_ICON: u16 = 0xe8bb;

pub struct Frame {
    pub insets: Cell<(i32, i32)>,
    pub panel: HWND,
    pub(super) controls: [HWND; 3],
    maximized: Cell<bool>,
    pub(super) background: Cell<COLORREF>,
    pub(super) dark: Cell<bool>,
    pub(super) hover: Cell<Option<u32>>,
    pub(super) pressed: Cell<Option<u32>>,
}

impl Frame {
    pub unsafe fn create(root: HWND, insets: (i32, i32)) -> Option<usize> {
        let panel = CreateWindowExW(
            0,
            w!("STATIC"),
            null_mut(),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            root,
            null_mut(),
            null_mut(),
            null_mut(),
        );
        if panel.is_null() {
            return None;
        }
        let mut controls = [null_mut(); 3];
        for (index, (hit, name)) in BUTTONS
            .into_iter()
            .zip([w!("Minimize"), w!("Maximize"), w!("Close")])
            .enumerate()
        {
            // Each HWND gives UI Automation its own name, bounds, and focus target.
            // The panel still draws it and the frame owns mouse input.
            let button = CreateWindowExW(
                0,
                w!("BUTTON"),
                name,
                WS_CHILD | WS_TABSTOP,
                0,
                0,
                0,
                0,
                panel,
                hit as usize as _,
                null_mut(),
                null_mut(),
            );
            if button.is_null()
                || SetWindowSubclass(button, Some(button_proc), PANEL_SUBCLASS, hit as usize) == 0
            {
                DestroyWindow(panel);
                return None;
            }
            controls[index] = button;
        }
        let data = Box::into_raw(Box::new(Self {
            insets: Cell::new(insets),
            panel,
            controls,
            maximized: Cell::new(false),
            background: Cell::new(0x00f7_f7f5),
            dark: Cell::new(false),
            hover: Cell::new(None),
            pressed: Cell::new(None),
        })) as usize;
        if SetWindowSubclass(panel, Some(panel_proc), PANEL_SUBCLASS, data) == 0 {
            Self::destroy(data);
            return None;
        }
        Some(data)
    }

    // Both subclasses are installed and removed on the main window's GUI thread.
    pub unsafe fn borrow<'a>(data: usize) -> &'a Self {
        &*(data as *const Self)
    }

    pub unsafe fn destroy(data: usize) {
        let frame = Box::from_raw(data as *mut Self);
        RemoveWindowSubclass(frame.panel, Some(panel_proc), PANEL_SUBCLASS);
        DestroyWindow(frame.panel);
    }

    pub unsafe fn layout(&self, root: HWND) {
        let mut rect = RECT::default();
        if GetClientRect(root, &mut rect) != 0 && rect.right > 0 {
            let width = pixels(root, BUTTON_WIDTH);
            let height = pixels(root, HEIGHT);
            SetWindowPos(
                self.panel,
                null_mut(),
                rect.right - 3 * width,
                0,
                3 * width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            for (index, button) in self.controls.iter().enumerate() {
                SetWindowPos(
                    *button,
                    null_mut(),
                    index as i32 * width,
                    0,
                    width,
                    height,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            let maximized = IsZoomed(root) != 0;
            if self.maximized.replace(maximized) != maximized {
                SetWindowTextW(
                    self.controls[1],
                    if maximized {
                        w!("Restore")
                    } else {
                        w!("Maximize")
                    },
                );
            }
            self.repaint();
        }
    }

    pub unsafe fn set_appearance(&self, background: COLORREF, dark: bool) {
        self.background.set(background);
        self.dark.set(dark);
        self.repaint();
    }

    pub unsafe fn hit_test(&self, root: HWND, screen: LPARAM) -> Option<u32> {
        self.button_at(
            root,
            POINT {
                x: screen as i16 as i32,
                y: (screen >> 16) as i16 as i32,
            },
        )
    }

    unsafe fn button_at(&self, root: HWND, mut screen: POINT) -> Option<u32> {
        if ScreenToClient(self.panel, &mut screen) == 0
            || !(0..pixels(root, HEIGHT)).contains(&screen.y)
            || screen.x < 0
        {
            return None;
        }
        BUTTONS
            .get((screen.x / pixels(root, BUTTON_WIDTH)) as usize)
            .copied()
    }

    unsafe fn repaint(&self) {
        InvalidateRect(self.panel, null_mut(), 0);
    }

    pub unsafe fn update_title_bar_info(&self, root: HWND, lparam: LPARAM) {
        let Some(info) = (lparam as *mut TITLEBARINFOEX).as_mut() else {
            return;
        };
        let mut panel = RECT::default();
        if info.cbSize < size_of::<TITLEBARINFOEX>() as u32
            || GetWindowRect(self.panel, &mut panel) == 0
        {
            return;
        }
        let width = pixels(root, BUTTON_WIDTH);
        // System title-bar child IDs for minimize, maximize/restore, and close.
        for (index, child_id) in [2, 3, 5].into_iter().enumerate() {
            let left = panel.left + index as i32 * width;
            info.rgrect[child_id] = RECT {
                left,
                right: left + width,
                ..panel
            };
        }
    }

    unsafe fn set_hover(&self, hit: Option<u32>) {
        if self.hover.replace(hit) != hit {
            self.repaint();
        }
    }

    pub unsafe fn window_message(
        &self,
        root: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> Option<LRESULT> {
        let hit = wparam as u32;
        match msg {
            WM_NCMOUSEMOVE => {
                let hovered = self.hit_test(root, lparam);
                if hovered.is_some() && self.hover.get().is_none() {
                    TrackMouseEvent(&mut TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: root,
                        dwHoverTime: 0,
                    });
                }
                self.set_hover(hovered);
            }
            WM_NCMOUSELEAVE => self.set_hover(None),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if BUTTONS.contains(&hit) => {
                self.pressed.set(Some(hit));
                self.set_hover(Some(hit));
                SetCapture(root);
                self.repaint();
                return Some(0);
            }
            WM_MOUSEMOVE | WM_LBUTTONUP | WM_NCLBUTTONUP if self.pressed.get().is_some() => {
                let mut cursor = POINT::default();
                GetCursorPos(&mut cursor);
                let hovered = self.button_at(root, cursor);
                self.set_hover(hovered);
                if msg != WM_MOUSEMOVE {
                    let pressed = self.pressed.take();
                    ReleaseCapture();
                    self.repaint();
                    if let Some(hit) = hovered.filter(|_| pressed == hovered) {
                        if hit == HTCLOSE && GetKeyState(VK_SHIFT as i32) < 0 {
                            post_shift_close(root);
                        } else {
                            invoke(root, hit);
                        }
                    }
                }
                return Some(0);
            }
            WM_CANCELMODE | WM_CAPTURECHANGED if self.pressed.take().is_some() => self.repaint(),
            WM_ACTIVATE => self.repaint(),
            _ => {}
        }
        None
    }
}

pub(super) unsafe fn invoke(root: HWND, hit: u32) {
    let command = match hit {
        HTMINBUTTON => SC_MINIMIZE,
        HTMAXBUTTON if IsZoomed(root) != 0 => SC_RESTORE,
        HTMAXBUTTON => SC_MAXIMIZE,
        HTCLOSE => SC_CLOSE,
        _ => return,
    };
    PostMessageW(root, WM_SYSCOMMAND, command as WPARAM, 0);
}

unsafe extern "system" fn button_proc(
    button: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    hit: usize,
) -> LRESULT {
    let panel = GetParent(button);
    match msg {
        accessibility::WM_GETOBJECT if lparam as i32 == accessibility::ROOT_ID => {
            accessibility::provider(button, wparam, lparam)
        }
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            // Paint belongs to the panel even when the native proxy invalidates its button.
            let mut paint = windows_sys::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            BeginPaint(button, &mut paint);
            EndPaint(button, &paint);
            0
        }
        BM_CLICK => {
            invoke(GetParent(panel), hit as u32);
            0
        }
        WM_SETFOCUS | WM_KILLFOCUS => {
            InvalidateRect(panel, null_mut(), 0);
            DefSubclassProc(button, msg, wparam, lparam)
        }
        WM_NCDESTROY => {
            accessibility::disconnect(button);
            RemoveWindowSubclass(button, Some(button_proc), id);
            DefSubclassProc(button, msg, wparam, lparam)
        }
        _ => DefSubclassProc(button, msg, wparam, lparam),
    }
}
