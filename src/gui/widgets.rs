mod dialog;
mod escape;
mod menu;
mod paced;

use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::{Mutex, Once, OnceLock};
use std::time::Duration;

use iced::advanced::text::Paragraph as _;
use iced::alignment::{Horizontal, Vertical};
use iced::font::Weight;
use iced::widget::{
    column, container, mouse_area, row, scrollable, space, stack, svg, text, text_input,
    toggler, tooltip,
};
use iced::widget::button as iced_button;
use iced::widget::slider as iced_slider;
use iced::{Background, Border, Color, Font, Length, Padding, Pixels, Shadow, Size};
use crate::gui::Element;

pub use dialog::{dialog, layered, modal, DialogSpec};
pub use escape::escape_catcher;
pub use menu::{menu_overlay, menu_size, MenuEntry, MenuItem, MenuKey, MenuState};
pub use paced::paced;

use super::glyphs;
use super::theme::{blend, dim, radius, size, tint, Colors};

pub const SANS: Font = Font::with_name("IBM Plex Sans");
pub const MONO: Font = Font::with_name("IBM Plex Mono");

pub const FONTS: [&[u8]; 5] = [
    include_bytes!("../../fonts/IBMPlexSans-Regular.ttf"),
    include_bytes!("../../fonts/IBMPlexSans-Medium.ttf"),
    include_bytes!("../../fonts/IBMPlexSans-SemiBold.ttf"),
    include_bytes!("../../fonts/IBMPlexMono-Regular.ttf"),
    include_bytes!("../../fonts/IBMPlexMono-Medium.ttf"),
];

pub fn sans(weight: Weight) -> Font {
    Font { weight, ..SANS }
}

pub fn mono(weight: Weight) -> Font {
    Font { weight, ..MONO }
}

pub const MEDIUM: Weight = Weight::Medium;
pub const SEMIBOLD: Weight = Weight::Semibold;

pub fn load_fonts() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let mut system = iced::advanced::graphics::text::font_system()
            .write()
            .unwrap_or_else(|e| e.into_inner());
        for bytes in FONTS {
            system.load_font(Cow::Borrowed(bytes));
        }
    });
}

pub fn measure(content: &str, font: Font, size: f32) -> Size {
    type Key = (String, String, u16, u32);
    static CACHE: OnceLock<Mutex<HashMap<Key, Size>>> = OnceLock::new();
    let family = match font.family {
        iced::font::Family::Name(name) => name.to_string(),
        other => format!("{other:?}"),
    };
    let key = (content.to_string(), family, font.weight as u16, size.to_bits());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Some(found) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return *found;
    }
    load_fonts();
    let paragraph = iced::advanced::graphics::text::Paragraph::with_text(iced::advanced::Text {
        content,
        bounds: Size::INFINITE,
        size: Pixels(size),
        line_height: text::LineHeight::default(),
        font,
        align_x: iced::advanced::text::Alignment::Left,
        align_y: Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    });
    let bounds = paragraph.min_bounds();
    let mut cache = cache.lock().unwrap_or_else(|e| e.into_inner());
    if cache.len() > 20_000 {
        cache.clear();
    }
    cache.insert(key, bounds);
    bounds
}

pub fn text_width(content: &str, font: Font, size: f32) -> f32 {
    measure(content, font, size).width
}

pub fn elide(content: &str, font: Font, size: f32, max_width: f32) -> String {
    if text_width(content, font, size) <= max_width {
        return content.to_string();
    }
    let chars: Vec<char> = content.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let candidate: String = chars[..mid].iter().collect::<String>() + "\u{2026}";
        if text_width(&candidate, font, size) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    chars[..lo].iter().collect::<String>().trim_end().to_string() + "\u{2026}"
}

pub fn faded(color: Color, enabled: bool, factor: f32) -> Color {
    if enabled {
        color
    } else {
        Color {
            a: color.a * factor,
            ..color
        }
    }
}

pub fn icon<'a, M: 'a>(name: &str, size: f32, color: Color) -> Element<'a, M> {
    match glyphs::handle(name) {
        Some(handle) => svg(handle)
            .width(size)
            .height(size)
            .style(move |_, _| svg::Style { color: Some(color) })
            .into(),
        None => space().width(size).height(size).into(),
    }
}

pub fn logo<'a, M: 'a>(c: Colors, height: f32, with_name: bool) -> Element<'a, M> {
    let [_, _, w, h] = if with_name {
        glyphs::LOGO_FULL_BOX
    } else {
        glyphs::LOGO_MARK_BOX
    };
    svg(glyphs::logo_handle(c.logo_lime, c.logo_orange, with_name))
        .width(height * w / h)
        .height(height)
        .into()
}

pub fn label<'a>(content: impl text::IntoFragment<'a>, size: f32, color: Color) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
    text(content).size(size).font(SANS).color(color)
}

pub fn body<'a>(c: Colors, content: impl text::IntoFragment<'a>) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
    label(content, size::BODY, c.text_primary)
}

pub fn caption<'a>(c: Colors, content: impl text::IntoFragment<'a>) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
    label(content, size::CAPTION, c.text_muted)
}

pub fn title<'a>(c: Colors, content: impl text::IntoFragment<'a>) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
    label(content, size::TITLE, c.text_primary).font(sans(SEMIBOLD))
}

pub fn section_label<'a>(c: Colors, content: &str) -> text::Text<'a, iced::Theme, crate::gui::Renderer> {
    label(content.to_uppercase(), size::SECTION, c.text_muted).font(sans(SEMIBOLD))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Kind {
    #[default]
    Ghost,
    Primary,
    Subtle,
    Flat,
}

pub struct Button<'a, M> {
    c: Colors,
    kind: Kind,
    label: String,
    icon: Option<&'static str>,
    icon_size: Option<f32>,
    trailing: Option<&'static str>,
    compact: bool,
    destructive: bool,
    on_press: Option<M>,
    width: Option<Length>,
    height: Option<f32>,
    tip: Option<String>,
    text_color: Option<Color>,
    _life: std::marker::PhantomData<&'a ()>,
}

pub fn button<'a, M>(c: Colors, label: impl Into<String>) -> Button<'a, M> {
    Button {
        c,
        kind: Kind::Ghost,
        label: label.into(),
        icon: None,
        icon_size: None,
        trailing: None,
        compact: false,
        destructive: false,
        on_press: None,
        width: None,
        height: None,
        tip: None,
        text_color: None,
        _life: std::marker::PhantomData,
    }
}

pub fn icon_button<'a, M: Clone + 'a>(c: Colors, name: &'static str) -> Button<'a, M> {
    button(c, "").icon(name)
}

impl<'a, M: Clone + 'a> Button<'a, M> {
    pub fn kind(mut self, kind: Kind) -> Self {
        self.kind = kind;
        self
    }
    pub fn primary(self) -> Self {
        self.kind(Kind::Primary)
    }
    pub fn subtle(self) -> Self {
        self.kind(Kind::Subtle)
    }
    pub fn flat(self) -> Self {
        self.kind(Kind::Flat)
    }
    pub fn icon(mut self, name: &'static str) -> Self {
        self.icon = Some(name);
        self
    }
    pub fn icon_size(mut self, size: f32) -> Self {
        self.icon_size = Some(size);
        self
    }
    pub fn trailing(mut self, name: &'static str) -> Self {
        self.trailing = Some(name);
        self
    }
    pub fn compact(mut self) -> Self {
        self.compact = true;
        self
    }
    pub fn compact_if(mut self, on: bool) -> Self {
        self.compact = on;
        self
    }
    pub fn destructive(mut self) -> Self {
        self.destructive = true;
        self
    }
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
    pub fn on_press_maybe(mut self, message: Option<M>) -> Self {
        self.on_press = message;
        self
    }
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = Some(width.into());
        self
    }
    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }
    pub fn tooltip(mut self, tip: impl Into<String>) -> Self {
        self.tip = Some(tip.into());
        self
    }
    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    fn control_height(&self) -> f32 {
        if let Some(h) = self.height {
            h
        } else if self.compact {
            dim::COMPACT_BUTTON_HEIGHT
        } else if self.kind == Kind::Subtle {
            dim::NODE_FOOTER_BUTTON
        } else {
            dim::CONTROL_HEIGHT
        }
    }
}

impl<'a, M: Clone + 'a> From<Button<'a, M>> for Element<'a, M> {
    fn from(b: Button<'a, M>) -> Self {
        let c = b.c;
        let enabled = b.on_press.is_some();
        let kind = b.kind;
        let fg = b.text_color.unwrap_or(match kind {
            Kind::Primary => c.text_on_accent,
            _ if b.destructive => c.text_destructive,
            Kind::Subtle => c.text_icon,
            _ if b.label.is_empty() => c.text_muted,
            _ => c.text_primary,
        });
        let fg = faded(fg, enabled, 0.45);
        let height = b.control_height();
        let icon_size = b
            .icon_size
            .unwrap_or(if kind == Kind::Subtle { 12.0 } else { 14.0 });
        let font_size = if kind == Kind::Subtle { 11.0 } else { size::BUTTON };
        let weight = if kind == Kind::Primary { SEMIBOLD } else { MEDIUM };
        let mut content = row![].spacing(6).align_y(Vertical::Center);
        if let Some(name) = b.icon {
            content = content.push(icon(name, icon_size, fg));
        }
        let icon_only = b.label.is_empty() && b.icon.is_some();
        if !b.label.is_empty() {
            content = content.push(
                text(b.label)
                    .size(font_size)
                    .font(sans(weight))
                    .color(fg)
                    .wrapping(text::Wrapping::None),
            );
        }
        if let Some(name) = b.trailing {
            let s = if name.starts_with("chevron") { 8.0 } else { icon_size };
            content = content.push(icon(name, s, fg));
        }
        let pad_x = if icon_only {
            0.0
        } else if kind == Kind::Subtle {
            8.0
        } else {
            12.0
        };
        let radius_px = if kind == Kind::Subtle || b.compact {
            radius::SMALL
        } else {
            radius::CONTROL
        };
        let inner = container(content)
            .center_y(height)
            .align_x(Horizontal::Center)
            .padding(Padding::from([0.0, pad_x]));
        let inner = if icon_only {
            inner.width(height)
        } else {
            inner
        };
        let widget = iced::widget::button(inner)
            .padding(0)
            .height(height)
            .width(b.width.unwrap_or(Length::Shrink))
            .style(move |_, status| {
                let hot = matches!(status, iced_button::Status::Hovered | iced_button::Status::Pressed);
                let background = match kind {
                    Kind::Primary if hot => c.accent_hover,
                    Kind::Primary => c.accent,
                    Kind::Subtle if hot => c.subtle_hover,
                    Kind::Subtle => c.bg_subtle,
                    Kind::Flat if hot => c.hover_overlay,
                    Kind::Flat => Color::TRANSPARENT,
                    Kind::Ghost if hot => c.control_hover,
                    Kind::Ghost => c.bg_raised,
                };
                let background = faded(background, enabled, 0.45);
                let border_color = if hot { c.border_hover } else { c.border_strong };
                iced_button::Style {
                    background: Some(background.into()),
                    text_color: fg,
                    border: Border {
                        color: faded(border_color, enabled, 0.45),
                        width: if kind == Kind::Ghost { 1.0 } else { 0.0 },
                        radius: radius_px.into(),
                    },
                    shadow: Shadow::default(),
                    snap: true,
                }
            })
            .on_press_maybe(b.on_press);
        let element: Element<'a, M> = widget.into();
        match b.tip {
            Some(tip) => with_tooltip(c, element, tip),
            None => element,
        }
    }
}

pub fn with_tooltip<'a, M: 'a>(c: Colors, content: impl Into<Element<'a, M>>, tip: impl Into<String>) -> Element<'a, M> {
    let tip: String = tip.into();
    if tip.is_empty() {
        return content.into();
    }
    with_tooltip_if(c, content, tip, true)
}

pub fn with_tooltip_if<'a, M: 'a>(
    c: Colors,
    content: impl Into<Element<'a, M>>,
    tip: impl Into<String>,
    shown: bool,
) -> Element<'a, M> {
    let tip: Element<'a, M> = if shown {
        container(text(tip.into()).size(11).font(SANS).color(c.text_primary))
            .padding(Padding::from([8.0, 10.0]))
            .max_width(360)
            .style(move |_| container::Style {
                background: Some(c.bg_tooltip.into()),
                border: Border {
                    color: c.border_strong,
                    width: 1.0,
                    radius: radius::CONTROL.into(),
                },
                text_color: Some(c.text_primary),
                ..container::Style::default()
            })
            .into()
    } else {
        space().width(0).height(0).into()
    };
    tooltip(content, tip, tooltip::Position::Bottom).gap(6).delay(Duration::from_millis(400)).into()
}

pub fn switch<'a, M: 'a>(
    c: Colors,
    checked: bool,
    label_text: Option<String>,
    on_toggle: Option<impl Fn(bool) -> M + 'a>,
    compact: bool,
) -> Element<'a, M> {
    let enabled = on_toggle.is_some();
    let height = if compact { 18.0 } else { 22.0 };
    let mut t = toggler(checked).size(height).style(move |_, status| {
        let hovered = matches!(status, toggler::Status::Hovered { .. });
        let track = if checked {
            if hovered {
                c.accent_hover
            } else {
                c.accent
            }
        } else if hovered {
            blend(c.switch_track_off, tint(c.text_primary, if c.dark { 0.16 } else { 0.12 }))
        } else {
            c.switch_track_off
        };
        let knob = if checked { c.text_on_accent } else { c.switch_knob_off };
        toggler::Style {
            background: faded(track, enabled, 0.5).into(),
            background_border_width: 0.0,
            background_border_color: Color::TRANSPARENT,
            foreground: faded(knob, enabled, 0.5).into(),
            foreground_border_width: 0.0,
            foreground_border_color: Color::TRANSPARENT,
            text_color: Some(c.text_primary),
            border_radius: None,
            padding_ratio: 0.1,
        }
    });
    if let Some(f) = on_toggle {
        t = t.on_toggle(f);
    }
    match label_text {
        Some(l) if !l.is_empty() => row![
            text(l)
                .size(size::BODY)
                .font(sans(MEDIUM))
                .color(c.text_primary)
                .width(Length::Fill),
            t
        ]
        .spacing(8)
        .align_y(Vertical::Center)
        .into(),
        _ => t.into(),
    }
}

pub fn slider_style(c: Colors) -> impl Fn(&iced::Theme, iced_slider::Status) -> iced_slider::Style {
    move |_, status| {
        let hot = matches!(status, iced_slider::Status::Hovered | iced_slider::Status::Dragged);
        iced_slider::Style {
            rail: iced_slider::Rail {
                backgrounds: (
                    c.accent.into(),
                    if hot { c.border_hover } else { c.border_strong }.into(),
                ),
                width: 4.0,
                border: Border {
                    radius: 2.0.into(),
                    ..Border::default()
                },
            },
            handle: iced_slider::Handle {
                shape: iced_slider::HandleShape::Circle {
                    radius: match status {
                        iced_slider::Status::Dragged => 8.0,
                        iced_slider::Status::Hovered => 7.7,
                        _ => 7.0,
                    },
                },
                background: if hot { c.accent_hover } else { c.accent }.into(),
                border_width: 2.0,
                border_color: c.bg_surface,
            },
        }
    }
}

pub fn slider<'a, T, M>(
    c: Colors,
    range: std::ops::RangeInclusive<T>,
    value: T,
    on_change: impl Fn(T) -> M + 'a,
) -> iced_slider::Slider<'a, T, M, iced::Theme>
where
    T: Copy + From<u8> + PartialOrd + 'a,
    f64: From<T>,
    M: Clone,
{
    iced::widget::slider(range, value, on_change)
        .height(20)
        .style(slider_style(c))
}

pub fn input_style(c: Colors, radius_px: f32) -> impl Fn(&iced::Theme, text_input::Status) -> text_input::Style {
    move |_, status| {
        let border = match status {
            text_input::Status::Focused { .. } => c.accent,
            text_input::Status::Hovered => c.border_hover,
            _ => c.border_strong,
        };
        text_input::Style {
            background: c.bg_inset.into(),
            border: Border {
                color: border,
                width: 1.0,
                radius: radius_px.into(),
            },
            icon: c.text_muted,
            placeholder: c.text_placeholder,
            value: if matches!(status, text_input::Status::Disabled) {
                c.text_disabled
            } else {
                c.text_primary
            },
            selection: c.accent_ring,
        }
    }
}

pub fn text_field<'a, M: Clone + 'a>(c: Colors, placeholder: &str, value: &str) -> text_input::TextInput<'a, M, iced::Theme, crate::gui::Renderer> {
    text_input(placeholder, value)
        .font(SANS)
        .size(size::BODY)
        .padding(Padding::from([7.0, 10.0]))
        .style(input_style(c, radius::CONTROL))
}

pub fn value_field<'a, M: Clone + 'a>(c: Colors, value: &str) -> text_input::TextInput<'a, M, iced::Theme, crate::gui::Renderer> {
    text_input("", value)
        .font(MONO)
        .size(size::VALUE)
        .align_x(Horizontal::Right)
        .width(64)
        .padding(Padding {
            top: 4.0,
            bottom: 4.0,
            left: 6.0,
            right: 8.0,
        })
        .style(input_style(c, radius::SMALL))
}

pub fn search_input<'a, M: Clone + 'a>(
    c: Colors,
    placeholder: &str,
    value: &str,
    large: bool,
) -> text_input::TextInput<'a, M, iced::Theme, crate::gui::Renderer> {
    let glyph = if large { 16.0 } else { 14.0 };
    text_input(placeholder, value)
        .font(SANS)
        .size(if large { 14.0 } else { size::BODY })
        .padding(Padding {
            top: if large { 10.0 } else { 7.0 },
            bottom: if large { 10.0 } else { 7.0 },
            left: 10.0 + glyph + 8.0,
            right: 10.0,
        })
        .style(input_style(c, radius::CONTROL))
}

pub fn search_field<'a, M: Clone + 'a>(
    c: Colors,
    input: text_input::TextInput<'a, M, iced::Theme, crate::gui::Renderer>,
    large: bool,
) -> Element<'a, M> {
    let glyph = if large { 16.0 } else { 14.0 };
    let height = if large { dim::SEARCH_HEIGHT_LARGE } else { dim::CONTROL_HEIGHT };
    stack![
        input,
        container(icon("search", glyph, c.text_muted))
            .padding(Padding {
                left: 10.0,
                ..Padding::ZERO
            })
            .center_y(height)
    ]
    .into()
}

pub fn segmented<'a, M: Clone + 'a>(
    c: Colors,
    items: &[&str],
    current: usize,
    on_select: impl Fn(usize) -> M + 'a,
) -> Element<'a, M> {
    let mut segments = row![].spacing(2);
    for (i, item) in items.iter().enumerate() {
        let active = i == current;
        segments = segments.push(
            iced::widget::button(
                container(
                    text(item.to_string())
                        .size(size::BUTTON)
                        .font(sans(MEDIUM))
                        .color(if active { c.text_primary } else { c.text_muted }),
                )
                .center_y(dim::SEGMENTED_INNER)
                .padding(Padding::from([0.0, 10.0])),
            )
            .padding(0)
            .style(move |_, status| {
                let hovered = matches!(status, iced_button::Status::Hovered | iced_button::Status::Pressed);
                let background = if active {
                    c.bg_subtle
                } else if hovered {
                    blend(c.bg_inset, tint(c.text_primary, if c.dark { 0.07 } else { 0.06 }))
                } else {
                    Color::TRANSPARENT
                };
                iced_button::Style {
                    background: Some(background.into()),
                    text_color: c.text_primary,
                    border: Border {
                        radius: radius::SMALL.into(),
                        ..Border::default()
                    },
                    ..iced_button::Style::default()
                }
            })
            .on_press(on_select(i)),
        );
    }
    container(segments)
        .padding(3)
        .height(dim::SEGMENTED_OUTER)
        .style(move |_| container::Style {
            background: Some(c.bg_inset.into()),
            border: Border {
                color: c.border_strong,
                width: 1.0,
                radius: radius::CONTROL.into(),
            },
            ..container::Style::default()
        })
        .into()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Neutral,
    Teal,
    Blue,
    Violet,
    Orange,
    Danger,
}

impl Tone {
    pub fn for_format(format: &str) -> Self {
        match format {
            "CLAP" => Tone::Teal,
            "VST3" | "VST2" => Tone::Orange,
            "LADSPA" => Tone::Violet,
            "LV2" => Tone::Blue,
            _ => Tone::Neutral,
        }
    }

    pub fn colors(self, c: Colors) -> (Color, Color) {
        match self {
            Tone::Teal => (c.cat_hardware, c.badge_text_teal),
            Tone::Blue => (c.cat_virtual, c.badge_text_blue),
            Tone::Violet => (c.cat_plugin, c.badge_text_violet),
            Tone::Orange => (c.cat_app, c.badge_text_orange),
            Tone::Danger => (c.text_destructive, c.text_destructive),
            Tone::Neutral => (c.text_muted, c.text_muted),
        }
    }
}

pub fn badge<'a, M: 'a>(c: Colors, content: &str, tone: Tone, small: bool) -> Element<'a, M> {
    let (base, fg) = tone.colors(c);
    container(
        text(content.to_string())
            .size(if small { size::NODE_TAG } else { size::BADGE })
            .font(mono(MEDIUM))
            .color(fg),
    )
    .padding(Padding::from([0.0, if small { 4.0 } else { 6.0 }]))
    .center_y(if small { 16.0 } else { 18.0 })
    .style(move |_| container::Style {
        background: if tone == Tone::Neutral {
            None
        } else {
            Some(tint(base, c.badge_alpha).into())
        },
        border: Border {
            color: c.border_strong,
            width: if tone == Tone::Neutral { 1.0 } else { 0.0 },
            radius: if small { radius::TAG } else { radius::SMALL }.into(),
        },
        ..container::Style::default()
    })
    .into()
}

pub fn divider<'a, M: 'a>(c: Colors, vertical: bool, strong: bool) -> Element<'a, M> {
    let color = if strong { c.border_strong } else { c.border_hairline };
    let body = container(space())
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..container::Style::default()
        });
    if vertical {
        body.width(1).height(20).into()
    } else {
        body.width(Length::Fill).height(1).into()
    }
}

pub fn card_style(c: Colors) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.bg_surface.into()),
        border: Border {
            color: c.border_strong,
            width: 1.0,
            radius: radius::CARD.into(),
        },
        ..container::Style::default()
    }
}

pub fn panel_style(c: Colors) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(c.bg_panel.into()),
        text_color: Some(c.text_primary),
        ..container::Style::default()
    }
}

pub fn fill_style(color: Color) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(color.into()),
        ..container::Style::default()
    }
}

pub fn rounded_style(background: Color, border: Color, radius_px: f32) -> impl Fn(&iced::Theme) -> container::Style {
    move |_| container::Style {
        background: Some(background.into()),
        border: Border {
            color: border,
            width: if border.a > 0.0 { 1.0 } else { 0.0 },
            radius: radius_px.into(),
        },
        ..container::Style::default()
    }
}

pub fn scroll_style(c: Colors) -> impl Fn(&iced::Theme, scrollable::Status) -> scrollable::Style {
    move |_, status| {
        let (hovered, dragged) = match status {
            scrollable::Status::Hovered {
                is_vertical_scrollbar_hovered,
                is_horizontal_scrollbar_hovered,
                ..
            } => (is_vertical_scrollbar_hovered || is_horizontal_scrollbar_hovered, false),
            scrollable::Status::Dragged {
                is_vertical_scrollbar_dragged,
                is_horizontal_scrollbar_dragged,
                ..
            } => (false, is_vertical_scrollbar_dragged || is_horizontal_scrollbar_dragged),
            _ => (false, false),
        };
        let thumb = if dragged {
            c.text_secondary
        } else if hovered {
            c.text_muted
        } else {
            c.border_strong
        };
        let rail = scrollable::Rail {
            background: if hovered || dragged {
                Some(c.hover_overlay.into())
            } else {
                None
            },
            border: Border {
                radius: 5.0.into(),
                ..Border::default()
            },
            scroller: scrollable::Scroller {
                background: thumb.into(),
                border: Border {
                    radius: 3.0.into(),
                    ..Border::default()
                },
            },
        };
        scrollable::Style {
            container: container::Style::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
            auto_scroll: scrollable::AutoScroll {
                background: Background::Color(c.bg_raised),
                border: Border {
                    color: c.border_strong,
                    width: 1.0,
                    radius: radius::CONTROL.into(),
                },
                shadow: Shadow::default(),
                icon: c.text_primary,
            },
        }
    }
}

pub fn scroll<'a, M: 'a>(c: Colors, content: impl Into<Element<'a, M>>) -> scrollable::Scrollable<'a, M, iced::Theme, crate::gui::Renderer> {
    scrollable(content)
        .direction(scrollable::Direction::Vertical(
            scrollable::Scrollbar::new()
                .width(dim::SCROLL_BAR_WIDTH)
                .scroller_width(dim::SCROLL_BAR_WIDTH - 4.0)
                .margin(0)
                .spacing(dim::SCROLL_GAP),
        ))
        .style(scroll_style(c))
}

pub fn dialog_header<'a, M: 'a>(
    c: Colors,
    heading: &str,
    subtitle: &str,
    trailing: Option<Element<'a, M>>,
) -> Element<'a, M> {
    let mut texts = column![title(c, heading.to_string()).wrapping(text::Wrapping::None)].spacing(4);
    if !subtitle.is_empty() {
        texts = texts.push(caption(c, subtitle.to_string()));
    }
    let mut bar = row![container(texts).width(Length::Fill)].spacing(12);
    if let Some(t) = trailing {
        bar = bar.push(t);
    }
    bar.into()
}

pub fn window_body<'a, M: 'a>(c: Colors, content: impl Into<Element<'a, M>>) -> Element<'a, M> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(panel_style(c))
        .into()
}

pub fn clickable<'a, M: Clone + 'a>(content: impl Into<Element<'a, M>>, on_press: M) -> Element<'a, M> {
    mouse_area(content)
        .on_press(on_press)
        .interaction(iced::mouse::Interaction::Pointer)
        .into()
}
