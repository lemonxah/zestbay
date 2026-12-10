use serde::{Deserialize, Serialize};

pub const SIZES: [usize; 3] = [22, 32, 64];
pub const LETTERS: &str = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum IconStyle {
    #[default]
    Speaker,
    Headphones,
    Monitor,
    Microphone,
    StudioMic,
    Headset,
}

impl IconStyle {
    pub const ALL: [IconStyle; 6] = [
        IconStyle::Speaker,
        IconStyle::Headphones,
        IconStyle::Monitor,
        IconStyle::Microphone,
        IconStyle::StudioMic,
        IconStyle::Headset,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            IconStyle::Speaker => "speaker",
            IconStyle::Headphones => "headphones",
            IconStyle::Monitor => "monitor",
            IconStyle::Microphone => "microphone",
            IconStyle::StudioMic => "studio-mic",
            IconStyle::Headset => "headset",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            IconStyle::Speaker => "Speaker",
            IconStyle::Headphones => "Headphones",
            IconStyle::Monitor => "Studio monitor",
            IconStyle::Microphone => "Microphone",
            IconStyle::StudioMic => "Studio mic",
            IconStyle::Headset => "Headset",
        }
    }

    pub fn parse(text: &str) -> Option<IconStyle> {
        let t = text.trim().to_ascii_lowercase().replace(['_', ' '], "-");
        match t.as_str() {
            "speaker" | "speakers" => Some(IconStyle::Speaker),
            "headphones" | "headphone" => Some(IconStyle::Headphones),
            "monitor" | "studio-monitor" => Some(IconStyle::Monitor),
            "microphone" | "mic" => Some(IconStyle::Microphone),
            "studio-mic" | "studio-microphone" | "condenser" => Some(IconStyle::StudioMic),
            "headset" => Some(IconStyle::Headset),
            _ => None,
        }
    }

    fn fill_span(self) -> f32 {
        match self {
            IconStyle::Speaker => 0.0,
            IconStyle::Headphones => 25.0,
            IconStyle::Monitor => 56.0,
            IconStyle::Microphone => 36.0,
            IconStyle::StudioMic => 40.0,
            IconStyle::Headset => 22.0,
        }
    }

    fn layers(self, size: usize) -> &'static [u8] {
        macro_rules! by_size {
            ($name:literal) => {
                match size {
                    22 => include_bytes!(concat!("../images/volume/", $name, "-22.layers")),
                    32 => include_bytes!(concat!("../images/volume/", $name, "-32.layers")),
                    _ => include_bytes!(concat!("../images/volume/", $name, "-64.layers")),
                }
            };
        }
        match self {
            IconStyle::Speaker => by_size!("speaker"),
            IconStyle::Headphones => by_size!("headphones"),
            IconStyle::Monitor => by_size!("monitor"),
            IconStyle::Microphone => by_size!("microphone"),
            IconStyle::StudioMic => by_size!("studio-mic"),
            IconStyle::Headset => by_size!("headset"),
        }
    }
}

fn badge_mask(size: usize) -> &'static [u8] {
    match size {
        22 => include_bytes!("../images/volume/badge-22.mask"),
        32 => include_bytes!("../images/volume/badge-32.mask"),
        _ => include_bytes!("../images/volume/badge-64.mask"),
    }
}

fn letter_masks(size: usize) -> &'static [u8] {
    match size {
        22 => include_bytes!("../images/volume/letters-22.mask"),
        32 => include_bytes!("../images/volume/letters-32.mask"),
        _ => include_bytes!("../images/volume/letters-64.mask"),
    }
}

pub const ZEST: &str = "zest";
const ZEST_BASE: [u8; 3] = [0xf4, 0x8d, 0x11];
const ZEST_LEVEL: [u8; 3] = [0x96, 0xdc, 0x2e];

pub const COLORS: [(&str, &str, [u8; 3]); 11] = [
    (ZEST, "Zest", ZEST_BASE),
    ("orange", "Orange", [0xf4, 0x8d, 0x11]),
    ("lime", "Lime", [0x96, 0xdc, 0x2e]),
    ("red", "Red", [0xef, 0x44, 0x44]),
    ("pink", "Pink", [0xec, 0x48, 0x99]),
    ("purple", "Purple", [0xa8, 0x55, 0xf7]),
    ("blue", "Blue", [0x3b, 0x82, 0xf6]),
    ("cyan", "Cyan", [0x22, 0xd3, 0xee]),
    ("yellow", "Yellow", [0xfa, 0xcc, 0x15]),
    ("white", "White", [0xf5, 0xf5, 0xf5]),
    ("grey", "Grey", [0x9c, 0xa3, 0xaf]),
];

pub fn parse_color(text: &str) -> Option<String> {
    let t = text.trim().to_ascii_lowercase();
    let t = if t == "gray" { "grey".to_string() } else { t };
    if COLORS.iter().any(|(key, _, _)| *key == t) {
        return Some(t);
    }
    let hex = t.strip_prefix('#').unwrap_or(&t);
    let hex = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => return None,
    };
    if hex.chars().all(|c| c.is_ascii_hexdigit()) {
        Some(format!("#{hex}"))
    } else {
        None
    }
}

pub fn rgb(color: &str) -> [u8; 3] {
    if let Some((_, _, c)) = COLORS.iter().find(|(key, _, _)| *key == color) {
        return *c;
    }
    let hex = color.trim_start_matches('#');
    let byte = |i: usize| hex.get(i..i + 2).and_then(|h| u8::from_str_radix(h, 16).ok()).unwrap_or(0);
    if hex.len() == 6 { [byte(0), byte(2), byte(4)] } else { ZEST_BASE }
}

pub fn hex(color: &str) -> String {
    let [r, g, b] = rgb(color);
    format!("#{r:02x}{g:02x}{b:02x}")
}

fn palette(color: &str) -> ([u8; 3], [u8; 3]) {
    if color == ZEST {
        return (ZEST_BASE, ZEST_LEVEL);
    }
    let base = rgb(color);
    let level = base.map(|c| (c as f32 + (255.0 - c as f32) * 0.4).round() as u8);
    (base, level)
}

pub fn first_letter(name: &str) -> Option<char> {
    name.chars().find(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase())
}

pub fn parse_letter(text: &str) -> Option<char> {
    let mut chars = text.trim().chars();
    let c = chars.next()?.to_ascii_uppercase();
    (chars.next().is_none() && LETTERS.contains(c)).then_some(c)
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub style: IconStyle,
    pub color: String,
    pub letter: Option<char>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            style: IconStyle::Speaker,
            color: ZEST.to_string(),
            letter: None,
        }
    }
}

fn over(dst: &mut [f32; 4], color: [u8; 3], alpha: f32) {
    if alpha <= 0.0 {
        return;
    }
    let out_a = alpha + dst[3] * (1.0 - alpha);
    for i in 0..3 {
        let src = color[i] as f32 / 255.0;
        dst[i] = (src * alpha + dst[i] * dst[3] * (1.0 - alpha)) / out_a;
    }
    dst[3] = out_a;
}

fn render_rgba(look: &Look, level: f64, muted: bool, size: usize) -> Vec<[f32; 4]> {
    let size = SIZES.into_iter().find(|&s| s >= size).unwrap_or(64);
    let layers = look.style.layers(size);
    let (base_rgb, level_rgb) = palette(&look.color);
    let silent = muted || level <= 0.0;
    let level = level.clamp(0.0, 1.0) as f32;
    let span = look.style.fill_span() * size as f32 / 64.0;
    let mut out = vec![[0.0f32; 4]; size * size];
    for (px, dst) in out.iter_mut().enumerate() {
        let l = &layers[px * 4..px * 4 + 4];
        if !silent && l[2] > 0 {
            let t = l[3] as f32 / 255.0;
            let coverage = if span <= 0.0 {
                if level >= t { 1.0 } else { 0.0 }
            } else {
                ((level - t) * span + 0.5).clamp(0.0, 1.0)
            };
            over(dst, level_rgb, l[2] as f32 / 255.0 * coverage);
        }
        let shape = if silent { l[1] } else { l[0] };
        over(dst, base_rgb, shape as f32 / 255.0);
    }
    if let Some(index) = look.letter.and_then(|c| LETTERS.find(c)) {
        let badge = badge_mask(size);
        let (x0, side) = (badge[0] as usize, badge[1] as usize);
        let masks = badge.get(2..).unwrap_or_default();
        let glyph = letter_masks(size).get(index * side * side..(index + 1) * side * side);
        for (px, dst) in out.iter_mut().enumerate() {
            let ring = masks[px * 2 + 1] as f32 / 255.0;
            dst[3] *= 1.0 - ring;
            let (x, y) = (px % size, px / size);
            let ink = match glyph {
                Some(g) if (x0..x0 + side).contains(&x) && (x0..x0 + side).contains(&y) => {
                    g[(y - x0) * side + (x - x0)] as f32 / 255.0
                }
                _ => 0.0,
            };
            over(dst, base_rgb, masks[px * 2] as f32 / 255.0 * (1.0 - ink));
        }
    }
    out
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

pub fn argb(look: &Look, level: f64, muted: bool, size: usize) -> Vec<u8> {
    render_rgba(look, level, muted, size)
        .into_iter()
        .flat_map(|[r, g, b, a]| [byte(a), byte(r), byte(g), byte(b)])
        .collect()
}

pub fn png(look: &Look, level: f64, muted: bool, size: usize) -> Vec<u8> {
    let size = SIZES.into_iter().find(|&s| s >= size).unwrap_or(64);
    let rgba: Vec<u8> = render_rgba(look, level, muted, size)
        .into_iter()
        .flat_map(|[r, g, b, a]| [byte(r), byte(g), byte(b), byte(a)])
        .collect();
    encode_png(size as u32, size as u32, &rgba)
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    for &d in data {
        a = (a + d as u32) % 65521;
        b = (b + a) % 65521;
    }
    (b << 16) | a
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn encode_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let row = width as usize * 4;
    let mut raw = Vec::with_capacity((row + 1) * height as usize);
    for line in rgba.chunks(row) {
        raw.push(0);
        raw.extend_from_slice(line);
    }
    let mut z = vec![0x78, 0x01];
    let blocks: Vec<&[u8]> = raw.chunks(65535).collect();
    for (i, block) in blocks.iter().enumerate() {
        z.push(u8::from(i + 1 == blocks.len()));
        let len = block.len() as u16;
        z.extend_from_slice(&len.to_le_bytes());
        z.extend_from_slice(&(!len).to_le_bytes());
        z.extend_from_slice(block);
    }
    z.extend_from_slice(&adler32(&raw).to_be_bytes());
    let mut ihdr = Vec::with_capacity(13);
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &z);
    chunk(&mut out, b"IEND", &[]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assets_match_their_sizes() {
        for size in SIZES {
            for style in IconStyle::ALL {
                assert_eq!(style.layers(size).len(), size * size * 4, "{style:?} {size}");
            }
            let badge = badge_mask(size);
            let side = badge[1] as usize;
            assert_eq!(badge.len(), 2 + size * size * 2);
            assert!(badge[0] as usize + side <= size);
            assert_eq!(letter_masks(size).len(), LETTERS.len() * side * side);
        }
    }

    #[test]
    fn colors_parse() {
        assert_eq!(parse_color("Blue").as_deref(), Some("blue"));
        assert_eq!(parse_color("gray").as_deref(), Some("grey"));
        assert_eq!(parse_color("#ABC").as_deref(), Some("#aabbcc"));
        assert_eq!(parse_color("12ab34").as_deref(), Some("#12ab34"));
        assert_eq!(parse_color("#12ab3"), None);
        assert_eq!(parse_color("nope"), None);
        assert_eq!(rgb("#12ab34"), [0x12, 0xab, 0x34]);
        assert_eq!(hex("red"), "#ef4444");
    }

    #[test]
    fn letters_and_styles_parse() {
        assert_eq!(first_letter("  lsp Limiter"), Some('L'));
        assert_eq!(first_letter("\u{e9}cho 2"), Some('C'));
        assert_eq!(first_letter("---"), None);
        assert_eq!(parse_letter("k"), Some('K'));
        assert_eq!(parse_letter("7"), Some('7'));
        assert_eq!(parse_letter("ab"), None);
        assert_eq!(parse_letter("?"), None);
        for style in IconStyle::ALL {
            assert_eq!(IconStyle::parse(style.as_str()), Some(style));
        }
        assert_eq!(IconStyle::parse("Mic"), Some(IconStyle::Microphone));
    }

    fn lit(look: &Look, level: f64, muted: bool) -> usize {
        argb(look, level, muted, 32).chunks(4).filter(|p| p[0] > 128).count()
    }

    #[test]
    fn level_shows_in_every_style() {
        for style in IconStyle::ALL {
            let look = Look { style, ..Look::default() };
            let quiet = lit(&look, 0.2, false);
            let loud = lit(&look, 1.0, false);
            assert!(loud > quiet, "{style:?}: {quiet} vs {loud}");
            assert_ne!(argb(&look, 1.0, true, 32), argb(&look, 1.0, false, 32), "{style:?}");
        }
    }

    #[test]
    fn letter_badge_changes_the_corner() {
        let plain = Look::default();
        let a = Look { letter: Some('A'), ..Look::default() };
        let b = Look { letter: Some('B'), ..Look::default() };
        assert_ne!(argb(&plain, 0.5, false, 22), argb(&a, 0.5, false, 22));
        assert_ne!(argb(&a, 0.5, false, 22), argb(&b, 0.5, false, 22));
    }

    #[test]
    fn colors_change_pixels_and_png_encodes() {
        let zest = Look::default();
        let blue = Look { color: "blue".into(), ..Look::default() };
        assert_ne!(argb(&zest, 0.8, false, 22), argb(&blue, 0.8, false, 22));
        assert_eq!(argb(&zest, 0.8, false, 22).len(), 22 * 22 * 4);
        let png = png(&blue, 0.5, false, 64);
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert!(png.ends_with(&[0xae, 0x42, 0x60, 0x82]));
        assert_eq!(crc32(b"IEND"), 0xae42_6082);
    }
}
