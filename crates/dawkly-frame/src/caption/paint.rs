use windows_sys::Win32::{
    Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{
        BeginPaint, CreateFontIndirectW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
        FillRect, GetGlyphIndicesW, SelectObject, SetBkMode, SetTextColor, ANTIALIASED_QUALITY,
        DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, GGI_MARK_NONEXISTING_GLYPHS, HDC, HFONT,
        HGDIOBJ, LOGFONTW, PAINTSTRUCT, TRANSPARENT,
    },
    UI::{
        Input::KeyboardAndMouse::{GetActiveWindow, GetFocus},
        Shell::{DefSubclassProc, RemoveWindowSubclass},
        WindowsAndMessaging::{
            GetClientRect, GetParent, IsZoomed, HTCLOSE, HTMAXBUTTON, HTMINBUTTON, HTTRANSPARENT,
            WM_COMMAND, WM_ERASEBKGND, WM_NCDESTROY, WM_NCHITTEST, WM_PAINT,
        },
    },
};

use super::super::pixels;
use super::{
    invoke, Frame, BUTTONS, BUTTON_WIDTH, CLOSE_ICON, MAXIMIZE_ICON, MINIMIZE_ICON, RESTORE_ICON,
};

struct PaintDc {
    hwnd: HWND,
    paint: PAINTSTRUCT,
    hdc: HDC,
}

impl PaintDc {
    unsafe fn begin(hwnd: HWND) -> Self {
        let mut paint = PAINTSTRUCT::default();
        let hdc = BeginPaint(hwnd, &mut paint);
        Self { hwnd, paint, hdc }
    }
}

impl Drop for PaintDc {
    fn drop(&mut self) {
        // SAFETY: self.hdc was opened by BeginPaint(self.hwnd, &mut self.paint).
        unsafe {
            EndPaint(self.hwnd, &self.paint);
        }
    }
}

struct SolidBrush(HGDIOBJ);

impl SolidBrush {
    unsafe fn fill(hdc: HDC, rect: &RECT, color: COLORREF) {
        let brush = Self(CreateSolidBrush(color));
        if !brush.0.is_null() {
            FillRect(hdc, rect, brush.0);
        }
    }
}

impl Drop for SolidBrush {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: self owns the brush handle created by CreateSolidBrush.
            unsafe {
                DeleteObject(self.0);
            }
        }
    }
}

struct CaptionFont {
    dc: HDC,
    font: HFONT,
    previous: HGDIOBJ,
}

impl Drop for CaptionFont {
    fn drop(&mut self) {
        // SAFETY: dc remains active until PaintDc drops after CaptionFont.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.font);
        }
    }
}

impl Frame {
    pub(super) unsafe fn paint(&self, root: HWND) {
        let dc = PaintDc::begin(self.panel);
        let mut bounds = RECT::default();
        GetClientRect(self.panel, &mut bounds);
        SolidBrush::fill(dc.hdc, &bounds, self.background.get());

        let dark = self.dark.get();
        let active = GetActiveWindow() == root;
        let maximized = IsZoomed(root) != 0;
        let focused = GetFocus();
        let width = pixels(root, BUTTON_WIDTH);
        let font = select_caption_font(dc.hdc, pixels(root, 10));
        SetBkMode(dc.hdc, TRANSPARENT as i32);
        for (index, button) in BUTTONS.into_iter().enumerate() {
            let left = index as i32 * width;
            let mut button_bounds = RECT {
                left,
                right: left + width,
                ..bounds
            };
            let hover = self.hover.get() == Some(button);
            let pressed = hover && self.pressed.get() == Some(button);
            if hover || focused == self.controls[index] {
                let fill = match (button, pressed, dark) {
                    (HTCLOSE, false, _) => 0x0023_13c4,
                    (HTCLOSE, true, _) => 0x001a_0f9b,
                    (_, true, true) => 0x0035_3535,
                    (_, false, true) => 0x0026_2626,
                    (_, true, false) => 0x00d9_dcdc,
                    _ => 0x00ea_ecec,
                };
                SolidBrush::fill(dc.hdc, &button_bounds, fill);
            }
            if font.is_none() {
                continue;
            }
            let foreground = match (hover, button, dark, active) {
                (true, HTCLOSE, _, _) => 0x00ff_ffff,
                (true, _, true, _) => 0x00e2_e2e2,
                (_, _, true, true) => 0x00b0_b0b0,
                (_, _, true, false) => 0x007c_7c7c,
                (true, _, false, _) => 0x0031_2e1e,
                (_, _, false, true) => 0x0060_5b4c,
                _ => 0x0089_8578,
            };
            let glyph = match button {
                HTMINBUTTON => MINIMIZE_ICON,
                HTMAXBUTTON if maximized => RESTORE_ICON,
                HTMAXBUTTON => MAXIMIZE_ICON,
                _ => CLOSE_ICON,
            };
            SetTextColor(dc.hdc, foreground);
            DrawTextW(
                dc.hdc,
                &glyph,
                1,
                &mut button_bounds,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
    }
}

unsafe fn select_caption_font(dc: HDC, size: i32) -> Option<CaptionFont> {
    let mut descriptor = LOGFONTW {
        lfHeight: -size,
        lfQuality: ANTIALIASED_QUALITY,
        ..Default::default()
    };
    let characters = [MINIMIZE_ICON, MAXIMIZE_ICON, RESTORE_ICON, CLOSE_ICON];
    for face in ["Segoe Fluent Icons", "Segoe MDL2 Assets"] {
        descriptor.lfFaceName.fill(0);
        for (slot, code) in descriptor.lfFaceName.iter_mut().zip(face.encode_utf16()) {
            *slot = code;
        }
        let font = CreateFontIndirectW(&descriptor);
        if font.is_null() {
            continue;
        }
        let previous = SelectObject(dc, font);
        let mut glyphs = [0; 4];
        let count = GetGlyphIndicesW(
            dc,
            characters.as_ptr(),
            characters.len() as i32,
            glyphs.as_mut_ptr(),
            GGI_MARK_NONEXISTING_GLYPHS,
        );
        if count == characters.len() as u32 && !glyphs.contains(&u16::MAX) {
            return Some(CaptionFont { dc, font, previous });
        }
        SelectObject(dc, previous);
        DeleteObject(font);
    }
    None
}

pub(super) unsafe extern "system" fn panel_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    data: usize,
) -> LRESULT {
    match msg {
        // Let the owner receive non-client hit testing, including Windows Snap Layouts.
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_ERASEBKGND => 1,
        WM_COMMAND if lparam != 0 && wparam >> 16 == 0 => {
            invoke(GetParent(window), wparam as u16 as u32);
            0
        }
        WM_PAINT => {
            Frame::borrow(data).paint(GetParent(window));
            0
        }
        WM_NCDESTROY => {
            RemoveWindowSubclass(window, Some(panel_proc), id);
            DefSubclassProc(window, msg, wparam, lparam)
        }
        _ => DefSubclassProc(window, msg, wparam, lparam),
    }
}
