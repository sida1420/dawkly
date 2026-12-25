//! Windows Direct2D + DirectWrite COLRv1 color emoji rasterizer with thread-local cache.
//! Falls back cleanly to `None` for country flags (handled by Twemoji) or if COM/D2D fails.
use iced_core::image::Handle;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    core::w,
    Win32::{
        Foundation::RPC_E_CHANGED_MODE,
        Graphics::{
            Direct2D::{
                Common::{
                    D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT, D2D_RECT_F,
                },
                D2D1CreateFactory, ID2D1Factory, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                D2D1_FACTORY_TYPE_SINGLE_THREADED, D2D1_RENDER_TARGET_PROPERTIES,
                D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            },
            DirectWrite::{
                DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat, DWRITE_FACTORY_TYPE_SHARED,
                DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_MEASURING_MODE_NATURAL,
            },
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Imaging::{
                CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
                WICBitmapCacheOnLoad,
            },
        },
        System::Com::{
            CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
        },
    },
};

const MAX_CACHE: usize = 512;

struct Rasterizer {
    wic: IWICImagingFactory,
    d2d: ID2D1Factory,
    dwrite: IDWriteFactory,
    formats: HashMap<u32, IDWriteTextFormat>,
}

struct Cache {
    engine: Option<Option<Rasterizer>>,
    images: HashMap<(String, u32), Option<Handle>>,
}

impl Cache {
    fn new() -> Self {
        Self {
            engine: None,
            images: HashMap::new(),
        }
    }
}

thread_local! {
    static CACHE: RefCell<Cache> = RefCell::new(Cache::new());
}

pub(crate) fn is_flag(value: &str) -> bool {
    (value.starts_with('\u{1f3f4}')
        && value
            .chars()
            .nth(1)
            .is_some_and(|ch| ('\u{e0020}'..='\u{e007f}').contains(&ch)))
        || value
            .chars()
            .next()
            .is_some_and(|ch| ('\u{1f1e6}'..='\u{1f1ff}').contains(&ch))
}

impl Rasterizer {
    fn init() -> Option<Self> {
        // SAFETY: CoInitializeEx is safe to call per thread; RPC_E_CHANGED_MODE means
        // COM is already initialized on the UI thread with another concurrency model.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        if hr.is_err() && hr != RPC_E_CHANGED_MODE {
            return None;
        }
        // SAFETY: Standard in-process COM activation of the Windows Imaging Component factory.
        let wic: IWICImagingFactory =
            unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
                .ok()?;
        // SAFETY: Creates a thread-local single-threaded Direct2D factory with default options.
        let d2d: ID2D1Factory =
            unsafe { D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None) }.ok()?;
        // SAFETY: Creates a shared DirectWrite factory for measuring and drawing Segoe UI Emoji.
        let dwrite: IDWriteFactory =
            unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED) }.ok()?;
        Some(Self {
            wic,
            d2d,
            dwrite,
            formats: HashMap::new(),
        })
    }

    fn format(&mut self, px: u32) -> Option<IDWriteTextFormat> {
        if let Some(existing) = self.formats.get(&px) {
            return Some(existing.clone());
        }
        let font_size = (px as f32 * 0.78).max(8.);
        // SAFETY: Valid UTF-16 font family and locale literals passed to IDWriteFactory.
        let fmt = unsafe {
            self.dwrite.CreateTextFormat(
                w!("Segoe UI Emoji"),
                None,
                DWRITE_FONT_WEIGHT_NORMAL,
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                font_size,
                w!("en-us"),
            )
        }
        .ok()?;
        self.formats.insert(px, fmt.clone());
        Some(fmt)
    }

    fn draw(&mut self, emoji: &str, px: u32) -> Option<Handle> {
        let format = self.format(px)?;
        let utf16: Vec<u16> = emoji.encode_utf16().collect();
        let canvas = px as f32;
        // SAFETY: Valid UTF-16 slice and live IDWriteTextFormat handle.
        let layout = unsafe {
            self.dwrite
                .CreateTextLayout(&utf16, &format, canvas, canvas)
        }
        .ok()?;
        let mut metrics = Default::default();
        // SAFETY: Out-pointer points to a valid DWRITE_TEXT_METRICS struct on the stack.
        unsafe { layout.GetMetrics(&mut metrics) }.ok()?;
        // SAFETY: Allocates a software WIC bitmap with 32bpp premultiplied BGRA pixels.
        let bitmap = unsafe {
            self.wic
                .CreateBitmap(px, px, &GUID_WICPixelFormat32bppPBGRA, WICBitmapCacheOnLoad)
        }
        .ok()?;
        let props = D2D1_RENDER_TARGET_PROPERTIES {
            r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        };
        // SAFETY: Creates a Direct2D software render target backed by the WIC bitmap.
        let rt = unsafe { self.d2d.CreateWicBitmapRenderTarget(&bitmap, &props) }.ok()?;
        let white = D2D1_COLOR_F {
            r: 1.,
            g: 1.,
            b: 1.,
            a: 1.,
        };
        // SAFETY: Creates a solid brush on the live render target for fallback monochrome glyphs.
        let brush = unsafe { rt.CreateSolidColorBrush(&white, None) }.ok()?;
        let left = (canvas - metrics.width) * 0.5 - metrics.left;
        let top = (canvas - metrics.height) * 0.5 - metrics.top;
        let rect = D2D_RECT_F {
            left,
            top,
            right: left + canvas,
            bottom: top + canvas,
        };
        let clear = D2D1_COLOR_F {
            r: 0.,
            g: 0.,
            b: 0.,
            a: 0.,
        };
        // SAFETY: Paired BeginDraw/EndDraw with live text format and brush on the software target.
        unsafe {
            rt.BeginDraw();
            rt.Clear(Some(&clear));
            rt.DrawText(
                &utf16,
                &format,
                &rect,
                &brush,
                D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT,
                DWRITE_MEASURING_MODE_NATURAL,
            );
            rt.EndDraw(None, None).ok()?;
        }
        let stride = px * 4;
        let mut buf = vec![0u8; (stride * px) as usize];
        // SAFETY: `buf` is sized to `stride * px` bytes matching the `px x px` 32bpp WIC bitmap.
        unsafe { bitmap.CopyPixels(std::ptr::null(), stride, &mut buf) }.ok()?;
        bgra_premul_to_rgba(&mut buf).then(|| Handle::from_rgba(px, px, buf))
    }
}

fn bgra_premul_to_rgba(buf: &mut [u8]) -> bool {
    let mut visible = false;
    for px in buf.as_chunks_mut::<4>().0 {
        let a = px[3];
        if a == 0 {
            px[0] = 0;
            px[1] = 0;
            px[2] = 0;
            continue;
        }
        visible = true;
        let (b, g, r) = if a == 255 {
            (px[0], px[1], px[2])
        } else {
            let af = f32::from(a);
            (
                ((f32::from(px[0]) * 255.) / af).round().clamp(0., 255.) as u8,
                ((f32::from(px[1]) * 255.) / af).round().clamp(0., 255.) as u8,
                ((f32::from(px[2]) * 255.) / af).round().clamp(0., 255.) as u8,
            )
        };
        px[0] = r;
        px[1] = g;
        px[2] = b;
    }
    visible
}

/// Renders a color emoji using Windows Direct2D/DirectWrite (COLRv1 Fluent on Windows 11).
/// Returns `None` for country flags (rendered via Twemoji) or if rasterization fails.
pub fn render(emoji: &str, logical_size: u32) -> Option<Handle> {
    if emoji.is_empty() || is_flag(emoji) {
        return None;
    }
    let px = (logical_size.saturating_mul(2)).clamp(24, 96);
    CACHE.with(|cell| {
        let mut cache = cell.borrow_mut();
        if let Some(hit) = cache.images.get(&(emoji.to_owned(), px)) {
            return hit.clone();
        }
        if cache.images.len() >= MAX_CACHE {
            cache.images.clear();
        }
        let engine = cache.engine.get_or_insert_with(Rasterizer::init);
        let rendered = engine.as_mut().and_then(|r| r.draw(emoji, px));
        cache
            .images
            .insert((emoji.to_owned(), px), rendered.clone());
        rendered
    })
}

#[cfg(test)]
mod tests {
    use super::{is_flag, render};

    #[test]
    fn renders_color_emoji_and_skips_flags_and_empty() {
        assert!(render("😊", 16).is_some());
        assert!(render("🇺🇸", 16).is_none());
        assert!(render("", 16).is_none());
    }

    #[test]
    fn flag_detection_excludes_zwj_sequences_like_pirate_flag() {
        for flag in ["🇺🇸", "🏴󠁧󠁢󠁥󠁮󠁧󠁿", "🏴󠁧󠁢󠁳󠁣󠁴󠁿", "🏴󠁧󠁢󠁷󠁬󠁳󠁿"]
        {
            assert!(is_flag(flag), "{flag}");
            assert_eq!(
                crate::editor::emoji_font(flag),
                iced::Font::with_name("Twemoji Mozilla")
            );
        }
        for non_flag in ["🏴‍☠️", "🏴", "😀"] {
            assert!(!is_flag(non_flag), "{non_flag}");
            assert_eq!(
                crate::editor::emoji_font(non_flag),
                iced::Font::with_name("Segoe UI Emoji")
            );
        }
    }
}
