use std::collections::HashMap;

use iced::Color;

use super::palettes::{DEFAULTS, PALETTES};

#[derive(Debug, Clone, Default, serde::Deserialize)]
pub struct CustomTheme {
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub dark: HashMap<String, String>,
    #[serde(default)]
    pub light: HashMap<String, String>,
}

pub const PALETTE_IDS: [&str; 5] = ["zest", "catppuccin", "gruvbox", "nord", "solarized"];
pub const PALETTE_NAMES: [&str; 5] = ["Zest", "Catppuccin", "Gruvbox", "Nord", "Solarized"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Colors {
    pub dark: bool,
    pub bg_canvas: Color,
    pub bg_panel: Color,
    pub bg_surface: Color,
    pub bg_menu: Color,
    pub bg_raised: Color,
    pub bg_inset: Color,
    pub bg_hover: Color,
    pub bg_subtle: Color,
    pub border_strong: Color,
    pub border_hairline: Color,
    pub border_panel: Color,
    pub grid_dot: Color,
    pub menu_separator: Color,
    pub menu_hover: Color,
    pub control_hover: Color,
    pub border_hover: Color,
    pub subtle_hover: Color,
    pub hover_overlay: Color,
    pub text_primary: Color,
    pub text_strong: Color,
    pub text_secondary: Color,
    pub text_icon: Color,
    pub text_muted: Color,
    pub text_placeholder: Color,
    pub text_disabled: Color,
    pub text_on_accent: Color,
    pub text_destructive: Color,
    pub accent: Color,
    pub accent_faint: Color,
    pub accent_ring: Color,
    pub accent_hover: Color,
    pub accent_alt: Color,
    pub bypass: Color,
    pub bypass_faint: Color,
    pub logo_orange: Color,
    pub logo_lime: Color,
    pub sig_audio: Color,
    pub sig_midi: Color,
    pub sig_video: Color,
    pub meter_low: Color,
    pub meter_hot: Color,
    pub meter_clip: Color,
    pub meter_track: Color,
    pub wire_opacity: f32,
    pub wire_width: f32,
    pub wire_width_active: f32,
    pub cat_hardware: Color,
    pub cat_virtual: Color,
    pub cat_app: Color,
    pub cat_plugin: Color,
    pub cat_midi: Color,
    pub cat_subgraph: Color,
    pub chip_alpha: f32,
    pub badge_alpha: f32,
    pub badge_text_teal: Color,
    pub badge_text_blue: Color,
    pub badge_text_violet: Color,
    pub badge_text_orange: Color,
    pub chart_series: [Color; 8],
    pub chart_other: Color,
    pub chart_grid: Color,
    pub chart_baseline: Color,
    pub bg_tooltip: Color,
    pub switch_track_off: Color,
    pub switch_knob_off: Color,
    pub shadow_node: Color,
    pub shadow_node_y: f32,
    pub shadow_node_blur: f32,
    pub shadow_menu: Color,
    pub shadow_menu_y: f32,
    pub shadow_menu_blur: f32,
}

impl Colors {
    pub fn resolve(palette: &str, dark: bool) -> Self {
        Self::resolve_with(palette, dark, &[])
    }

    pub fn resolve_with(palette: &str, dark: bool, custom: &[CustomTheme]) -> Self {
        let builtin = PALETTES
            .iter()
            .find(|(name, is_dark, _)| *name == palette && *is_dark == dark)
            .map(|(_, _, table)| *table);
        let custom_table = custom
            .iter()
            .find(|t| t.id == palette)
            .map(|t| if dark { &t.dark } else { &t.light });
        let lookup = |key: &str| -> Option<Color> {
            if let Some(table) = builtin {
                return table.iter().find(|(k, _)| *k == key).map(|(_, v)| hex_color(v));
            }
            custom_table.and_then(|t| t.get(key)).map(|v| hex_color(v))
        };
        let pick = |key: &str| -> Color {
            lookup(key).unwrap_or_else(|| {
                DEFAULTS
                    .iter()
                    .find(|(k, _, _)| *k == key)
                    .map(|(_, d, l)| hex_color(if dark { d } else { l }))
                    .unwrap_or(Color::from_rgb(1.0, 0.0, 1.0))
            })
        };
        let either = |d: &str, l: &str| hex_color(if dark { d } else { l });
        let bg_menu = pick("bgMenu");
        let bg_raised = pick("bgRaised");
        let bg_subtle = pick("bgSubtle");
        let border_strong = pick("borderStrong");
        let border_hairline = pick("borderHairline");
        let text_primary = pick("textPrimary");
        let accent = pick("accent");
        let cat_hardware = pick("catHardware");
        let text_destructive = pick("textDestructive");
        let text_muted = pick("textMuted");
        let bg_hover = pick("bgHover");
        let over = |a_dark: f32, a_light: f32| tint(text_primary, if dark { a_dark } else { a_light });
        let series_dark = ["#3987e5", "#d95926", "#199e70", "#c98500", "#d55181", "#008300", "#9085e9", "#e66767"];
        let series_light = ["#2a78d6", "#eb6834", "#1baf7a", "#eda100", "#e87ba4", "#008300", "#6250d6", "#e34948"];
        let series = if dark { series_dark } else { series_light };
        Self {
            dark,
            bg_canvas: pick("bgCanvas"),
            bg_panel: pick("bgPanel"),
            bg_surface: pick("bgSurface"),
            bg_menu,
            bg_raised,
            bg_inset: pick("bgInset"),
            bg_hover,
            bg_subtle,
            border_strong,
            border_hairline,
            border_panel: pick("borderPanel"),
            grid_dot: pick("gridDot"),
            menu_separator: if dark { border_strong } else { border_hairline },
            menu_hover: blend(bg_menu, over(0.10, 0.08)),
            control_hover: blend(bg_raised, over(0.10, 0.08)),
            border_hover: blend(border_strong, over(0.22, 0.18)),
            subtle_hover: blend(bg_subtle, over(0.14, 0.12)),
            hover_overlay: over(0.10, 0.08),
            text_primary,
            text_strong: pick("textStrong"),
            text_secondary: pick("textSecondary"),
            text_icon: pick("textIcon"),
            text_muted,
            text_placeholder: hex_color("#7b8390"),
            text_disabled: pick("textDisabled"),
            text_on_accent: pick("textOnAccent"),
            text_destructive,
            accent,
            accent_faint: tint(accent, if dark { 0.14 } else { 0.12 }),
            accent_ring: tint(accent, if dark { 0.26 } else { 0.22 }),
            accent_hover: pick("accentHover"),
            accent_alt: lookup("accentAlt").unwrap_or(cat_hardware),
            bypass: either("#f0a040", "#b36b00"),
            bypass_faint: if dark {
                Color::from_rgba(240.0 / 255.0, 160.0 / 255.0, 64.0 / 255.0, 0.16)
            } else {
                Color::from_rgba(179.0 / 255.0, 107.0 / 255.0, 0.0, 0.12)
            },
            logo_orange: either("#f48d11", "#e07c00"),
            logo_lime: either("#96dc2e", "#6aaa12"),
            sig_audio: pick("sigAudio"),
            sig_midi: pick("sigMidi"),
            sig_video: pick("sigVideo"),
            meter_low: either("#199e70", "#1baf7a"),
            meter_hot: either("#c98500", "#eda100"),
            meter_clip: text_destructive,
            meter_track: bg_subtle,
            wire_opacity: if dark { 0.8 } else { 0.85 },
            wire_width: 1.75,
            wire_width_active: 2.25,
            cat_hardware,
            cat_virtual: pick("catVirtual"),
            cat_app: pick("catApp"),
            cat_plugin: pick("catPlugin"),
            cat_midi: pick("catMidi"),
            cat_subgraph: pick("catSubgraph"),
            chip_alpha: if dark { 0.16 } else { 0.12 },
            badge_alpha: if dark { 0.14 } else { 0.12 },
            badge_text_teal: either("#5fd6c3", "#0b7a69"),
            badge_text_blue: either("#8fc3ff", "#1f5fae"),
            badge_text_violet: either("#b9a5fb", "#4f3fb8"),
            badge_text_orange: either("#f5b35a", "#b3461a"),
            chart_series: series.map(hex_color),
            chart_other: text_muted,
            chart_grid: either("#262b33", "#e3e6ea"),
            chart_baseline: either("#383c45", "#c9ced6"),
            bg_tooltip: if dark { bg_hover } else { bg_menu },
            switch_track_off: if dark { border_strong } else { hex_color("#cfd3d9") },
            switch_knob_off: either("#9aa1ad", "#ffffff"),
            shadow_node: if dark {
                Color::from_rgba(0.0, 0.0, 0.0, 0.35)
            } else {
                Color::from_rgba(20.0 / 255.0, 24.0 / 255.0, 32.0 / 255.0, 0.10)
            },
            shadow_node_y: if dark { 8.0 } else { 4.0 },
            shadow_node_blur: if dark { 24.0 } else { 14.0 },
            shadow_menu: if dark {
                Color::from_rgba(0.0, 0.0, 0.0, 0.45)
            } else {
                Color::from_rgba(20.0 / 255.0, 24.0 / 255.0, 32.0 / 255.0, 0.18)
            },
            shadow_menu_y: 12.0,
            shadow_menu_blur: 32.0,
        }
    }

    pub fn token(&self, token: &str) -> Option<Color> {
        Some(match token {
            "accent" => self.accent,
            "catHardware" => self.cat_hardware,
            "catVirtual" => self.cat_virtual,
            "catSubgraph" => self.cat_subgraph,
            "catApp" => self.cat_app,
            "catPlugin" => self.cat_plugin,
            "catMidi" => self.cat_midi,
            "textDestructive" => self.text_destructive,
            _ => return None,
        })
    }

    pub fn iced_theme(&self) -> iced::Theme {
        iced::Theme::custom(
            "ZestBay",
            iced::theme::Palette {
                background: self.bg_panel,
                text: self.text_primary,
                primary: self.accent,
                success: self.cat_hardware,
                warning: self.bypass,
                danger: self.text_destructive,
            },
        )
    }
}

pub fn blend(base: Color, over: Color) -> Color {
    let a = over.a;
    Color {
        r: base.r * (1.0 - a) + over.r * a,
        g: base.g * (1.0 - a) + over.g * a,
        b: base.b * (1.0 - a) + over.b * a,
        a: base.a,
    }
}

pub fn tint(color: Color, alpha: f32) -> Color {
    Color { a: alpha, ..color }
}

pub fn hex_color(hex: &str) -> Color {
    let hex = hex.trim().trim_start_matches('#');
    let channel = |i: usize| {
        hex.get(i..i + 2)
            .and_then(|s| u8::from_str_radix(s, 16).ok())
            .unwrap_or(0)
    };
    match hex.len() {
        8 => Color::from_rgba8(channel(2), channel(4), channel(6), channel(0) as f32 / 255.0),
        3 => {
            let one = |i: usize| {
                hex.get(i..i + 1)
                    .and_then(|s| u8::from_str_radix(s, 16).ok())
                    .unwrap_or(0)
                    * 17
            };
            Color::from_rgb8(one(0), one(1), one(2))
        }
        _ => Color::from_rgb8(channel(0), channel(2), channel(4)),
    }
}

pub fn to_hex(color: Color) -> String {
    let [r, g, b, _] = color.into_rgba8();
    format!("#{r:02x}{g:02x}{b:02x}")
}

pub mod size {
    pub const TITLE: f32 = 18.0;
    pub const HERO: f32 = 32.0;
    pub const LIST_PRIMARY: f32 = 14.0;
    pub const BODY: f32 = 13.0;
    pub const BUTTON: f32 = 12.0;
    pub const CAPTION: f32 = 12.0;
    pub const SECTION: f32 = 11.0;
    pub const MONO: f32 = 11.0;
    pub const VALUE: f32 = 12.0;
    pub const BADGE: f32 = 10.0;
    pub const NODE_TAG: f32 = 9.0;
    pub const TABLE_HEADER: f32 = 10.0;
}

pub mod radius {
    pub const WINDOW: f32 = 12.0;
    pub const CARD: f32 = 10.0;
    pub const CONTROL: f32 = 8.0;
    pub const SMALL: f32 = 6.0;
    pub const TAG: f32 = 4.0;
}

pub mod dim {
    pub const GRID: f32 = 4.0;
    pub const DIALOG_PADDING: f32 = 24.0;
    pub const CARD_PADDING: f32 = 14.0;
    pub const TOOLBAR_HEIGHT: f32 = 52.0;
    pub const TOOLBAR_PADDING: f32 = 16.0;
    pub const STATUS_BAR_HEIGHT: f32 = 32.0;
    pub const CONTROL_HEIGHT: f32 = 32.0;
    pub const SEARCH_HEIGHT_LARGE: f32 = 40.0;
    pub const ROW_RULE: f32 = 52.0;
    pub const ROW_PLUGIN: f32 = 64.0;
    pub const ROW_TABLE: f32 = 44.0;
    pub const ROW_TABLE_HEADER: f32 = 30.0;
    pub const MENU_ITEM_HEIGHT: f32 = 32.0;
    pub const MENU_WIDTH: f32 = 220.0;
    pub const COMPACT_BUTTON_HEIGHT: f32 = 26.0;
    pub const SEGMENTED_OUTER: f32 = 30.0;
    pub const SEGMENTED_INNER: f32 = 24.0;
    pub const SCROLL_BAR_WIDTH: f32 = 10.0;
    pub const SCROLL_GAP: f32 = 4.0;
    pub const NODE_FOOTER_BUTTON: f32 = 22.0;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub node_width: f32,
    pub node_width_plugin: f32,
    pub node_max_width: f32,
    pub node_header: f32,
    pub node_port_row: f32,
    pub node_ports_top: f32,
    pub node_ports_bottom: f32,
    pub node_footer: f32,
    pub node_pin: f32,
    pub node_pin_hover: f32,
    pub node_chip: f32,
    pub node_glyph: f32,
    pub node_footer_btn: f32,
    pub node_preset_row: f32,
    pub node_volume_row: f32,
    pub node_pad_x: f32,
    pub radius_card: f32,
    pub radius_chip: f32,
    pub radius_tag: f32,
    pub size_node_title: f32,
    pub size_mono: f32,
    pub size_node_tag: f32,
    pub grid_pitch: f32,
    pub grid_offset: f32,
}

impl Metrics {
    pub fn new(card_row: f32, node_max_width: f32) -> Self {
        let scale = (card_row / 22.0).clamp(0.7, 1.45);
        let width_scale = 1.0 + (scale - 1.0) * 0.6;
        let s = |v: f32| (v * scale).round();
        let pin = (10.0 * scale).round().max(8.0);
        Self {
            node_width: (184.0 * width_scale).round(),
            node_width_plugin: (208.0 * width_scale).round(),
            node_max_width,
            node_header: s(34.0),
            node_port_row: s(22.0),
            node_ports_top: s(4.0),
            node_ports_bottom: s(8.0),
            node_footer: s(34.0),
            node_pin: pin,
            node_pin_hover: pin + 2.0,
            node_chip: (18.0 * scale).round().max(14.0),
            node_glyph: (12.0 * scale).round().max(10.0),
            node_footer_btn: s(22.0),
            node_preset_row: s(30.0),
            node_volume_row: s(28.0),
            node_pad_x: s(14.0),
            radius_card: 10.0,
            radius_chip: 5.0,
            radius_tag: 4.0,
            size_node_title: 12.0,
            size_mono: 11.0,
            size_node_tag: 9.0,
            grid_pitch: 24.0,
            grid_offset: 12.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_palettes_override_the_defaults() {
        let nord = Colors::resolve("nord", true);
        assert_eq!(nord.accent, hex_color("#88c0d0"));
        let zest = Colors::resolve("zest", true);
        assert_eq!(zest.accent, hex_color("#c9e265"));
        assert_eq!(Colors::resolve("zest", false).accent, hex_color("#5d7a00"));
    }

    #[test]
    fn card_metrics_follow_the_row_height() {
        let m = Metrics::new(22.0, 320.0);
        assert_eq!(m.node_header, 34.0);
        assert_eq!(m.node_width, 184.0);
        let big = Metrics::new(44.0, 320.0);
        assert_eq!(big.node_port_row, (22.0f32 * 1.45).round());
    }
}
