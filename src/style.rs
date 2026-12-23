//! Shared colors from the Dawkly desktop stylesheet.
use iced::{
    theme::Palette,
    widget::{button, container, text_input},
    Color, Theme,
};
use std::sync::OnceLock;

pub struct Colors {
    pub canvas: Color,
    pub surface: Color,
    pub timetable: Color,
    pub quiet_surface: Color,
    pub line: Color,
    pub grid: Color,
    pub text: Color,
    pub secondary: Color,
    pub quiet: Color,
    pub accent: Color,
    pub soft: Color,
    pub accent_ink: Color,
    pub menu: Color,
    pub menu_hover: Color,
    pub danger: Color,
}
const fn rgb(n: u32) -> Color {
    Color::from_rgb8((n >> 16) as u8, (n >> 8) as u8, n as u8)
}
const DARK: Colors = Colors {
    canvas: rgb(0x111214),
    timetable: rgb(0x161719),
    surface: rgb(0x202125),
    quiet_surface: rgb(0x2a2c31),
    line: rgb(0x34363b),
    grid: rgb(0x282a2d),
    text: rgb(0xf3f4f6),
    secondary: rgb(0xd0d3da),
    quiet: rgb(0xa1a7b1),
    accent: rgb(0x8fb5ff),
    soft: rgb(0x222d41),
    accent_ink: rgb(0xf3f4f6),
    menu: rgb(0xa6adb8),
    menu_hover: rgb(0xdde2ed),
    danger: rgb(0xffa2ac),
};
const LIGHT: Colors = Colors {
    canvas: rgb(0xf6f7fa),
    timetable: rgb(0xffffff),
    surface: rgb(0xffffff),
    quiet_surface: rgb(0xebeff5),
    line: rgb(0xd9dfe9),
    grid: rgb(0xe5e8ee),
    text: rgb(0x202632),
    secondary: rgb(0x4e5869),
    quiet: rgb(0x647188),
    accent: rgb(0x3462b0),
    soft: rgb(0xe1eafa),
    accent_ink: rgb(0x254985),
    menu: rgb(0x505c71),
    menu_hover: rgb(0x263653),
    danger: rgb(0xa93446),
};
impl Colors {
    pub fn day_surface(&self, weekend: bool) -> Color {
        if !weekend {
            return self.timetable;
        }
        let [r, g, b, _] = self.timetable.into_rgba8();
        Color::from_rgb8(
            r.saturating_sub(2),
            g.saturating_sub(2),
            b.saturating_sub(2),
        )
    }
}
pub fn colors(dark: bool) -> &'static Colors {
    if dark {
        &DARK
    } else {
        &LIGHT
    }
}
pub fn palette(theme: &Theme) -> &'static Colors {
    colors(theme.extended_palette().is_dark)
}
pub fn theme(dark: bool) -> Theme {
    static THEMES: [OnceLock<Theme>; 2] = [OnceLock::new(), OnceLock::new()];
    THEMES[dark as usize]
        .get_or_init(|| {
            let c = colors(dark);
            Theme::custom_with_fn(
                "Dawkly",
                Palette {
                    background: c.canvas,
                    text: c.text,
                    primary: c.accent,
                    danger: c.danger,
                    ..if dark { Theme::Dark } else { Theme::Light }.palette()
                },
                |p| {
                    let mut ex = iced::theme::palette::Extended::generate(p);
                    ex.background.weak.color = c.surface;
                    ex.background.weaker.color = c.quiet_surface;
                    ex.background.strong.color = c.line;
                    ex.primary.base.text = if dark { rgb(0x111827) } else { Color::WHITE };
                    ex
                },
            )
        })
        .clone()
}
// Keep a full mouse target around the thin thumb. Iced reserves the gutter
// only for overflowing content, so a short menu keeps its normal width.
pub fn scroll<'a>(
    content: impl Into<iced::Element<'a, crate::Message>>,
) -> iced::widget::Scrollable<'a, crate::Message> {
    use iced::widget::scrollable::{self, Direction, Scrollbar, Status};
    iced::widget::scrollable(content)
        .direction(Direction::Vertical(
            Scrollbar::new().width(10).scroller_width(4).spacing(2),
        ))
        .style(|theme, status| {
            let mut style = scrollable::default(theme, status);
            let opacity = match status {
                Status::Dragged {
                    is_vertical_scrollbar_dragged: true,
                    ..
                } => 0.62,
                Status::Hovered {
                    is_vertical_scrollbar_hovered: true,
                    ..
                } => 0.46,
                _ => 0.27,
            };
            let rail = &mut style.vertical_rail;
            rail.background = None;
            rail.scroller.background = palette(theme).text.scale_alpha(opacity).into();
            style
        })
}

pub fn panel(theme: &Theme) -> container::Style {
    let c = palette(theme);
    container::Style {
        background: Some(c.surface.into()),
        border: iced::border::rounded(6).width(1).color(c.line),
        ..Default::default()
    }
}
pub const POPUP_RADIUS: f32 = 12.;
pub fn field_border(c: &Colors, focus: bool) -> iced::Border {
    iced::border::rounded(7)
        .width(1)
        .color(if focus { c.accent } else { Color::TRANSPARENT })
}
pub fn popup(theme: &Theme) -> container::Style {
    let mut s = panel(theme);
    s.border.radius = POPUP_RADIUS.into();
    s
}

// Tiny-skia's quad shadow bypasses the repaint mask. Raster images honor it.
pub fn shadowed<'a>(
    pane: impl Into<iced::Element<'a, crate::Message>>,
    radius: f32,
) -> iced::widget::Stack<'a, crate::Message> {
    iced::widget::Stack::new()
        .push(pane)
        .push(iced::Element::new(Shadow(radius)))
}
struct Shadow(f32);

#[derive(Clone, Copy, PartialEq)]
struct ShadowKey {
    width: u32,
    height: u32,
    radius: f32,
    dark: bool,
}
type ShadowCache = std::cell::RefCell<Option<(ShadowKey, iced_core::image::Handle)>>;
const SIGMA: f32 = 18.; // CSS box-shadow blur radius 36px
const OFFSET: u32 = 12;
const PAD: u32 = 54; // three standard deviations

impl ShadowKey {
    fn raster(self) -> iced_core::image::Handle {
        let w = self.width + PAD * 2;
        let h = self.height + PAD * 2;
        let radius = self.radius.min(self.width.min(self.height) as f32 / 2.);
        let mask = image::GrayImage::from_fn(w, h, |x, y| {
            let dx = (x as f32 + 0.5 - w as f32 / 2.).abs() - self.width as f32 / 2. + radius;
            let dy = (y as f32 + 0.5 - h as f32 / 2.).abs() - self.height as f32 / 2. + radius;
            image::Luma([
                if dx.max(0.).powi(2) + dy.max(0.).powi(2) <= radius * radius {
                    255
                } else {
                    0
                },
            ])
        });
        let blurred = image::imageops::blur(&mask, SIGMA);
        let contact = (!self.dark).then(|| image::imageops::blur(&mask, 2.));
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for (x, y, p) in blurred.enumerate_pixels() {
            // The shadow layer is above the panel in the stack. Knock out its
            // unshifted silhouette so no shadow can cover the controls.
            if y + OFFSET < h && mask[(x, y + OFFSET)][0] != 0 {
                data.extend_from_slice(&[0; 4]);
            } else if let Some(small) = &contact {
                let a = p[0] as f32 * (38. / 255.);
                let b = if y + OFFSET - 2 < h {
                    small[(x, y + OFFSET - 2)][0] as f32 * (16. / 255.)
                } else {
                    0.
                };
                data.extend_from_slice(&[23, 59, 54, (a + b * (1. - a / 255.)).round() as u8]);
            } else {
                data.extend_from_slice(&[0, 0, 0, (p[0] as f32 * 0.6).round() as u8]);
            }
        }
        iced_core::image::Handle::from_rgba(w, h, data)
    }
}

impl iced_core::Widget<crate::Message, Theme, iced::Renderer> for Shadow {
    fn tag(&self) -> iced_core::widget::tree::Tag {
        iced_core::widget::tree::Tag::of::<ShadowCache>()
    }
    fn state(&self) -> iced_core::widget::tree::State {
        iced_core::widget::tree::State::new(ShadowCache::default())
    }
    fn size(&self) -> iced::Size<iced::Length> {
        iced::Size::new(iced::Length::Fill, iced::Length::Fill)
    }
    fn layout(
        &mut self,
        _: &mut iced_core::widget::Tree,
        _: &iced::Renderer,
        limits: &iced_core::layout::Limits,
    ) -> iced_core::layout::Node {
        iced_core::layout::Node::new(limits.max())
    }
    fn draw(
        &self,
        tree: &iced_core::widget::Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        _: &iced_core::renderer::Style,
        layout: iced_core::Layout<'_>,
        _: iced::mouse::Cursor,
        _: &iced::Rectangle,
    ) {
        let b = layout.bounds();
        let key = ShadowKey {
            width: b.width.round() as u32,
            height: b.height.round() as u32,
            radius: self.0,
            dark: theme.extended_palette().is_dark,
        };
        let mut cache = tree.state.downcast_ref::<ShadowCache>().borrow_mut();
        let handle = if let Some((_, handle)) = cache.as_ref().filter(|(old, _)| *old == key) {
            handle.clone()
        } else {
            let handle = key.raster();
            *cache = Some((key, handle.clone()));
            handle
        };
        let bounds = iced::Rectangle {
            x: b.x.round() - PAD as f32,
            y: b.y.round() - (PAD - OFFSET) as f32,
            width: (key.width + 2 * PAD) as f32,
            height: (key.height + 2 * PAD) as f32,
        };
        iced_core::image::Renderer::draw_image(
            renderer,
            iced_core::Image::new(handle),
            bounds,
            bounds,
        );
    }
}
pub fn input(theme: &Theme, status: text_input::Status) -> text_input::Style {
    let c = palette(theme);
    let focus = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: c.quiet_surface.into(),
        border: field_border(c, focus),
        placeholder: c.quiet,
        value: c.text,
        ..text_input::default(theme, status)
    }
}
pub fn toolbar(theme: &Theme, status: button::Status, active: bool) -> button::Style {
    let c = palette(theme);
    let hover = matches!(status, button::Status::Hovered | button::Status::Pressed);
    button::Style {
        text_color: if active || status == button::Status::Pressed {
            c.text
        } else if hover {
            c.menu_hover
        } else if status == button::Status::Disabled {
            c.menu.scale_alpha(0.5)
        } else {
            c.menu
        },
        background: (hover || active).then_some(c.quiet_surface.into()),
        border: iced::border::rounded(6),
        ..Default::default()
    }
}
pub fn secondary(theme: &Theme, status: button::Status) -> button::Style {
    let c = palette(theme);
    let over = matches!(status, button::Status::Hovered | button::Status::Pressed);
    let mut s = button::Style {
        background: Some(if over { c.soft } else { c.quiet_surface }.into()),
        text_color: if over { c.accent_ink } else { c.text },
        border: iced::border::rounded(7),
        ..Default::default()
    };
    if status == button::Status::Disabled {
        s.text_color = s.text_color.scale_alpha(0.46);
    }
    s
}
pub fn primary(theme: &Theme, status: button::Status) -> button::Style {
    let c = palette(theme);
    let mut s = button::primary(theme, status);
    let alpha = if status == button::Status::Disabled {
        0.46
    } else {
        1.
    };
    s.border = iced::border::rounded(7);
    s.background = Some(
        if status == button::Status::Hovered {
            Color::from_rgb(
                c.accent.r * 0.88 + c.text.r * 0.12,
                c.accent.g * 0.88 + c.text.g * 0.12,
                c.accent.b * 0.88 + c.text.b * 0.12,
            )
        } else {
            c.accent
        }
        .scale_alpha(alpha)
        .into(),
    );
    s.text_color = theme
        .extended_palette()
        .primary
        .base
        .text
        .scale_alpha(alpha);
    s
}

pub fn choice(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let c = palette(theme);
    let mut s = button::text(theme, status);
    if selected || matches!(status, button::Status::Hovered | button::Status::Pressed) {
        s.background = Some(if selected { c.soft } else { c.quiet_surface }.into());
        s.text_color = c.accent_ink;
    }
    s.border = iced::border::rounded(5);
    s
}
pub fn selected(theme: &Theme, status: button::Status) -> button::Style {
    choice(theme, status, true)
}
pub fn tray(theme: &Theme) -> container::Style {
    container::Style {
        background: Some(palette(theme).surface.into()),
        border: iced::border::rounded(crate::platform::tray::RADIUS),
        ..Default::default()
    }
}

#[test]
fn popup_blur_survives_partial_repaints() {
    use iced::{
        widget::{container, space},
        Font, Pixels, Rectangle, Size,
    };
    for theme in [Theme::Dark, Theme::Light] {
        let mut renderer = iced::Renderer::new(Font::default(), Pixels(14.));
        let pane = container(space()).width(180).height(120).style(popup);
        let root = container(shadowed(pane, POPUP_RADIUS)).padding(80);
        let bounds = Rectangle::with_size(Size::new(340., 280.));
        let mut ui = iced_runtime::UserInterface::build(
            root,
            bounds.size(),
            Default::default(),
            &mut renderer,
        );
        ui.draw(
            &mut renderer,
            &theme,
            &Default::default(),
            iced::mouse::Cursor::Unavailable,
        );
        for scale in [1., 1.25, 1.5, 1.75, 2.] {
            let size = Size::new((340. * scale) as u32, (280. * scale) as u32);
            let viewport = iced_graphics::Viewport::with_physical_size(size, scale);
            let mut pixels = tiny_skia::Pixmap::new(size.width, size.height).unwrap();
            let mut mask = tiny_skia::Mask::new(size.width, size.height).unwrap();
            renderer.draw(
                &mut pixels.as_mut(),
                &mut mask,
                &viewport,
                &[bounds],
                Color::WHITE,
            );
            let fresh = pixels.data().to_vec();
            let green = |y: f32| {
                pixels
                    .pixel((170. * scale) as u32, (y * scale) as u32)
                    .unwrap()
                    .green()
            };
            assert!(green(203.) < green(216.) && green(216.) < green(236.) && green(236.) < 255);
            assert_eq!(green(130.), palette(&theme).surface.into_rgba8()[1]);
            let mut once = Vec::new();
            for index in 0..12 {
                renderer.draw(
                    &mut pixels.as_mut(),
                    &mut mask,
                    &viewport,
                    &[
                        Rectangle::new(iced::Point::new(100., 124.), Size::new(4., 20.)),
                        Rectangle::new(iced::Point::new(164., 184.), Size::new(24., 40.)),
                    ],
                    Color::WHITE,
                );
                if index == 0 {
                    once = pixels.data().to_vec();
                }
            }
            assert!(pixels.data() == once, "accumulated at {scale}");
            // Fractional scaling can round masked blending by one channel level.
            // Repeated paints must still be byte-identical to the first partial paint.
            assert!(
                pixels
                    .data()
                    .iter()
                    .zip(&fresh)
                    .all(|(x, y)| x.abs_diff(*y) <= 1),
                "partial repaint changed the shadow at {scale}x"
            );
        }
    }
}
