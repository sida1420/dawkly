use std::ptr::null_mut;

use super::{Command, MenuEntry};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM},
    Graphics::Gdi::{
        CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, FillRect, GetDC, ReleaseDC,
        SelectObject, SetBkMode, SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
        DEFAULT_CHARSET, DEFAULT_PITCH, DT_CALCRECT, DT_HIDEPREFIX, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
        DT_SINGLELINE, DT_VCENTER, FW_NORMAL, HBRUSH, HDC, HFONT, HGDIOBJ, OUT_DEFAULT_PRECIS,
        TRANSPARENT,
    },
    UI::{
        Controls::{
            DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_DISABLED, ODS_GRAYED, ODS_NOACCEL, ODS_SELECTED,
            ODT_MENU,
        },
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::GetActiveWindow,
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, DestroyMenu, GetCursorPos, IsWindow, SetMenuInfo,
            TrackPopupMenu, HMENU, MENUINFO, MF_DISABLED, MF_GRAYED, MF_OWNERDRAW, MF_SEPARATOR,
            MIM_BACKGROUND, MNC_EXECUTE, TPM_NONOTIFY, TPM_RETURNCMD, TPM_RIGHTBUTTON, WM_DRAWITEM,
            WM_MEASUREITEM, WM_MENUCHAR, WM_NCDESTROY,
        },
    },
};

pub(super) fn colorref(color: iced::Color) -> u32 {
    let [r, g, b, _] = color.into_rgba8();
    u32::from(r) | (u32::from(g) << 8) | (u32::from(b) << 16)
}

pub(super) fn item_flags(entry: &MenuEntry) -> u32 {
    MF_OWNERDRAW
        | if entry.separator {
            MF_SEPARATOR | MF_GRAYED | MF_DISABLED
        } else if !entry.enabled {
            MF_GRAYED | MF_DISABLED
        } else {
            0
        }
}

struct GdiObj(HGDIOBJ);

impl GdiObj {
    fn brush(color: iced::Color) -> Self {
        // SAFETY: CreateSolidBrush returns a solid brush handle or null on failure.
        Self(unsafe { CreateSolidBrush(colorref(color)) })
    }

    fn ui_font(dpi: i32) -> Self {
        let face: Vec<u16> = "Segoe UI\0".encode_utf16().collect();
        // SAFETY: face is nul-terminated UTF-16 and all font parameters are plain integers.
        Self(unsafe {
            CreateFontW(
                -((13 * dpi + 48) / 96),
                0,
                0,
                0,
                FW_NORMAL as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                face.as_ptr(),
            )
        })
    }

    fn as_brush(&self) -> HBRUSH {
        self.0
    }

    fn as_font(&self) -> HFONT {
        self.0
    }
}

impl Drop for GdiObj {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: this wrapper owns the GDI object handle.
            unsafe {
                DeleteObject(self.0);
            }
        }
    }
}

struct SelectedObj {
    hdc: HDC,
    previous: HGDIOBJ,
}

impl SelectedObj {
    unsafe fn select(hdc: HDC, obj: HGDIOBJ) -> Self {
        let previous = if !hdc.is_null() && !obj.is_null() {
            SelectObject(hdc, obj)
        } else {
            null_mut()
        };
        Self { hdc, previous }
    }
}

impl Drop for SelectedObj {
    fn drop(&mut self) {
        if !self.hdc.is_null() && !self.previous.is_null() {
            // SAFETY: hdc and previous remain valid until painting/measuring finishes.
            unsafe {
                SelectObject(self.hdc, self.previous);
            }
        }
    }
}

struct OwnerDc {
    owner: HWND,
    hdc: HDC,
}

impl OwnerDc {
    unsafe fn get(owner: HWND) -> Option<Self> {
        let hdc = GetDC(owner);
        (!hdc.is_null()).then_some(Self { owner, hdc })
    }
}

impl Drop for OwnerDc {
    fn drop(&mut self) {
        // SAFETY: hdc was acquired with GetDC(self.owner).
        unsafe {
            ReleaseDC(self.owner, self.hdc);
        }
    }
}

struct BkModeGuard {
    hdc: HDC,
    previous: i32,
}

impl BkModeGuard {
    unsafe fn transparent(hdc: HDC) -> Self {
        Self {
            hdc,
            previous: SetBkMode(hdc, TRANSPARENT as i32),
        }
    }
}

impl Drop for BkModeGuard {
    fn drop(&mut self) {
        if self.previous != 0 {
            // SAFETY: restores the DC's prior background mix mode after drawing.
            unsafe {
                SetBkMode(self.hdc, self.previous);
            }
        }
    }
}

struct PopupMenu(HMENU);

impl PopupMenu {
    unsafe fn create() -> Option<Self> {
        let menu = CreatePopupMenu();
        (!menu.is_null()).then_some(Self(menu))
    }
}

impl Drop for PopupMenu {
    fn drop(&mut self) {
        // SAFETY: self owns the HMENU created by CreatePopupMenu.
        unsafe {
            DestroyMenu(self.0);
        }
    }
}

struct SubclassGuard {
    hwnd: HWND,
    id: usize,
    active: bool,
}

impl SubclassGuard {
    unsafe fn install(hwnd: HWND, id: usize, ctx: &mut MenuContext) -> Self {
        let active = SetWindowSubclass(
            hwnd,
            Some(menu_proc),
            id,
            (ctx as *mut MenuContext) as usize,
        ) != 0;
        Self { hwnd, id, active }
    }
}

impl Drop for SubclassGuard {
    fn drop(&mut self) {
        // SAFETY: `self.hwnd` was captured when this thread installed the subclass.
        let is_window = self.active && unsafe { IsWindow(self.hwnd) } != 0;
        if is_window {
            // SAFETY: hwnd is still a live window with this subclass installed.
            unsafe {
                RemoveWindowSubclass(self.hwnd, Some(menu_proc), self.id);
            }
        }
    }
}

struct MenuContext {
    entries: Vec<MenuEntry>,
    dark: bool,
    dpi: i32,
    owner: HWND,
    bg_brush: GdiObj,
    soft_brush: GdiObj,
    line_brush: GdiObj,
    font: GdiObj,
}

impl MenuContext {
    fn px(&self, logical: i32) -> i32 {
        (logical * self.dpi + 48) / 96
    }

    unsafe fn measure(&self, mis: &mut MEASUREITEMSTRUCT) -> bool {
        let Some(entry) = self.entries.get(mis.itemData) else {
            return false;
        };
        if entry.separator {
            mis.itemWidth = self.px(180) as u32;
            mis.itemHeight = self.px(9) as u32;
            return true;
        }
        let (label_w, accel_w) = if let Some(dc) = OwnerDc::get(self.owner) {
            let _font = SelectedObj::select(dc.hdc, self.font.as_font());
            (
                text_width(dc.hdc, &entry.label, 0),
                text_width(dc.hdc, &entry.accel, DT_NOPREFIX),
            )
        } else {
            (self.px(70), self.px(44))
        };
        mis.itemWidth =
            (self.px(12) + label_w + self.px(24) + accel_w + self.px(12)).max(self.px(180)) as u32;
        mis.itemHeight = self.px(28) as u32;
        true
    }

    unsafe fn draw(&self, dis: &DRAWITEMSTRUCT) -> bool {
        let Some(entry) = self.entries.get(dis.itemData) else {
            return false;
        };
        let colors = crate::style::colors(self.dark);
        let hdc = dis.hDC;
        let rc = dis.rcItem;
        FillRect(hdc, &rc, self.bg_brush.as_brush());
        if entry.separator {
            let y = (rc.top + rc.bottom) / 2;
            let line = RECT {
                left: rc.left + self.px(8),
                top: y,
                right: rc.right - self.px(8),
                bottom: y + self.px(1).max(1),
            };
            FillRect(hdc, &line, self.line_brush.as_brush());
            return true;
        }
        let selected = (dis.itemState & ODS_SELECTED) != 0;
        let disabled = (dis.itemState & (ODS_GRAYED | ODS_DISABLED)) != 0;
        let no_accel = (dis.itemState & ODS_NOACCEL) != 0;
        if selected && !disabled {
            let highlight = RECT {
                left: rc.left + self.px(3),
                top: rc.top + self.px(2),
                right: rc.right - self.px(3),
                bottom: rc.bottom - self.px(2),
            };
            FillRect(hdc, &highlight, self.soft_brush.as_brush());
        }
        let _font = SelectedObj::select(hdc, self.font.as_font());
        let _bk = BkModeGuard::transparent(hdc);
        let text_color = if disabled {
            colors.quiet
        } else if selected {
            colors.accent_ink
        } else {
            colors.text
        };
        SetTextColor(hdc, colorref(text_color));
        let mut text_rc = RECT {
            left: rc.left + self.px(12),
            top: rc.top,
            right: rc.right - self.px(12),
            bottom: rc.bottom,
        };
        let prefix_flag = if no_accel { DT_HIDEPREFIX } else { 0 };
        draw_text(
            hdc,
            &entry.label,
            &mut text_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | prefix_flag,
        );
        SetTextColor(
            hdc,
            colorref(if disabled || !selected {
                colors.quiet
            } else {
                colors.accent_ink
            }),
        );
        draw_text(
            hdc,
            &entry.accel,
            &mut text_rc,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        true
    }
}

unsafe fn draw_text(hdc: HDC, text: &[u16], rc: &mut RECT, flags: u32) {
    DrawTextW(hdc, text.as_ptr(), text.len() as i32, rc, flags);
}

unsafe fn text_width(hdc: HDC, text: &[u16], flags: u32) -> i32 {
    let mut rc = RECT::default();
    draw_text(hdc, text, &mut rc, flags | DT_CALCRECT | DT_SINGLELINE);
    rc.right - rc.left
}

unsafe extern "system" fn menu_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    let ctx = &*(data as *const MenuContext);
    match msg {
        WM_MEASUREITEM if lparam != 0 => {
            let mis = &mut *(lparam as *mut MEASUREITEMSTRUCT);
            if mis.CtlType == ODT_MENU && ctx.measure(mis) {
                return 1;
            }
        }
        WM_DRAWITEM if lparam != 0 => {
            let dis = &*(lparam as *mut DRAWITEMSTRUCT);
            if dis.CtlType == ODT_MENU && ctx.draw(dis) {
                return 1;
            }
        }
        WM_MENUCHAR => {
            if let Some(ch) =
                char::from_u32((wparam & 0xFFFF) as u32).map(|c| c.to_ascii_lowercase())
            {
                if let Some((pos, _)) = ctx
                    .entries
                    .iter()
                    .enumerate()
                    .find(|(_, e)| !e.separator && e.enabled && e.mnemonic == Some(ch))
                {
                    return ((MNC_EXECUTE as isize) << 16) | (pos as isize);
                }
            }
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(hwnd, Some(menu_proc), id);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

pub(super) fn popup(entries: Vec<MenuEntry>, dark: bool) -> Option<Command> {
    const MENU_SUBCLASS_ID: usize = 0x4441_574B;
    let colors = crate::style::colors(dark);
    // SAFETY: the active window belongs to this thread. MenuContext and its GDI
    // handles are declared before PopupMenu and SubclassGuard, so they outlive
    // TrackPopupMenu, subclass removal, and DestroyMenu.
    unsafe {
        let owner = GetActiveWindow();
        let mut point = POINT::default();
        if owner.is_null() || GetCursorPos(&mut point) == 0 {
            return None;
        }
        let dpi = (GetDpiForWindow(owner) as i32).max(96);
        let mut ctx = MenuContext {
            entries,
            dark,
            dpi,
            owner,
            bg_brush: GdiObj::brush(colors.surface),
            soft_brush: GdiObj::brush(colors.soft),
            line_brush: GdiObj::brush(colors.line),
            font: GdiObj::ui_font(dpi),
        };
        let menu = PopupMenu::create()?;
        let mi = MENUINFO {
            cbSize: std::mem::size_of::<MENUINFO>() as u32,
            fMask: MIM_BACKGROUND,
            dwStyle: 0,
            cyMax: 0,
            hbrBack: ctx.bg_brush.as_brush(),
            dwContextHelpID: 0,
            dwMenuData: 0,
        };
        SetMenuInfo(menu.0, &mi);
        for (i, entry) in ctx.entries.iter().enumerate() {
            let item_id = if entry.separator { 0 } else { i + 1 };
            AppendMenuW(menu.0, item_flags(entry), item_id, i as *const u16);
        }
        let _subclass = SubclassGuard::install(owner, MENU_SUBCLASS_ID, &mut ctx);
        let id = TrackPopupMenu(
            menu.0,
            TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
            point.x,
            point.y,
            0,
            owner,
            std::ptr::null(),
        );
        ctx.entries
            .get(usize::try_from(id - 1).ok()?)
            .and_then(|item| item.cmd)
    }
}
