use iced::Font;
use serde::Deserialize;

use crate::gui::widgets;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Dir {
    pub path: String,
    pub exists: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct PluginFormat {
    pub key: String,
    pub label: String,
    pub env_var: String,
    pub extra: Vec<Dir>,
    pub standard: bool,
    pub standard_overridden: bool,
    pub env_replaces_standard: bool,
    pub standard_dirs: Vec<Dir>,
    pub env_dirs: Vec<Dir>,
    pub cli_dirs: Vec<Dir>,
}

impl PluginFormat {
    pub fn description(&self) -> String {
        if self.standard_overridden {
            "Standard locations are off for this run (--no-standard-plugin-paths).".to_string()
        } else if self.env_replaces_standard {
            format!(
                "${} is set, so it is searched instead of the standard locations.",
                self.env_var
            )
        } else {
            format!("Also search the standard {} locations.", self.label)
        }
    }

    pub fn shows_standard_dirs(&self) -> bool {
        self.standard && !self.standard_overridden && !self.env_replaces_standard
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SessionInfo {
    pub current: String,
    pub path: String,
    pub sessions: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Validity {
    Invalid,
    Intermediate,
    Acceptable,
}

pub fn int_validate(input: &str, bottom: i64, top: i64) -> Validity {
    if input.is_empty() {
        return Validity::Intermediate;
    }
    let minus = input.starts_with('-');
    let plus = input.starts_with('+');
    if bottom >= 0 && minus {
        return Validity::Invalid;
    }
    if top < 0 && plus {
        return Validity::Invalid;
    }
    if input.len() == 1 && (plus || minus) {
        return Validity::Intermediate;
    }
    let digits = if plus || minus { &input[1..] } else { input };
    if digits.is_empty() || !digits.chars().all(|ch| ch.is_ascii_digit()) {
        return Validity::Invalid;
    }
    let Ok(magnitude) = digits.parse::<i64>() else {
        return Validity::Invalid;
    };
    let entered = if minus { -magnitude } else { magnitude };
    if entered >= bottom && entered <= top {
        return Validity::Acceptable;
    }
    if entered >= 0 {
        let length = digits.len();
        let top_length = if top != 0 {
            top.unsigned_abs().to_string().len()
        } else {
            1
        };
        if entered > top && -entered < bottom && length > top_length {
            Validity::Invalid
        } else {
            Validity::Intermediate
        }
    } else if entered < bottom {
        Validity::Invalid
    } else {
        Validity::Intermediate
    }
}

pub fn parse_int(input: &str) -> Option<i64> {
    let trimmed = input.trim();
    trimmed.strip_prefix('+').unwrap_or(trimmed).parse().ok()
}

pub fn format_number(n: f64) -> String {
    let s = if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    };
    if s.chars().count() <= 4 {
        return s;
    }
    let (int_part, rest) = match s.find('.') {
        Some(dot) => (&s[..dot], &s[dot..]),
        None => (s.as_str(), ""),
    };
    let (sign, digits) = match int_part.strip_prefix('-') {
        Some(d) => ("-", d),
        None => ("", int_part),
    };
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            grouped.push(' ');
        }
        grouped.push(ch);
    }
    format!("{sign}{grouped}{rest}")
}

pub fn dir_lines(dirs: &[Dir]) -> String {
    dirs.iter()
        .map(|d| {
            if d.exists {
                d.path.clone()
            } else {
                format!("{}  (missing)", d.path)
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub fn shortcut_status(status: &str) -> Option<(String, bool)> {
    if status == "off" || status.is_empty() {
        return None;
    }
    let destructive = status.starts_with("unavailable");
    let text = match status {
        "active" => "Registered with the desktop.".to_string(),
        "starting" => "Waiting for the desktop…".to_string(),
        other => format!(
            "Not available: {}. Bind your volume keys to zbctl master +5%, zbctl master -5% and zbctl master --mute instead.",
            other.strip_prefix("unavailable: ").unwrap_or(other)
        ),
    };
    Some((text, destructive))
}

pub fn search_words(query: &str) -> Vec<String> {
    query.to_lowercase().split_whitespace().map(str::to_string).collect()
}

pub fn matches_words(text: &str, words: &[String]) -> bool {
    let lower = text.to_lowercase();
    words.iter().all(|w| lower.contains(w.as_str()))
}

pub fn filter_section(
    label: &str,
    hint: &str,
    filter_rows: bool,
    texts: &[String],
    words: &[String],
) -> (bool, Vec<bool>) {
    let all = vec![true; texts.len()];
    if words.is_empty() || matches_words(label, words) {
        return (true, all);
    }
    if !filter_rows {
        let combined = format!("{label} {hint} {}", texts.join(" "));
        return (matches_words(&combined, words), all);
    }
    let mut shown = vec![false; texts.len()];
    let mut any = false;
    let mut pending: Option<usize> = None;
    for (i, text) in texts.iter().enumerate() {
        if text.trim().is_empty() {
            if any {
                pending = Some(i);
            }
            continue;
        }
        let ok = matches_words(&format!("{label} {text}"), words);
        shown[i] = ok;
        if ok {
            if let Some(p) = pending.take() {
                shown[p] = true;
            }
            any = true;
        }
    }
    (any, shown)
}

pub fn elide_middle(content: &str, font: Font, size: f32, max_width: f32) -> String {
    if widgets::text_width(content, font, size) <= max_width {
        return content.to_string();
    }
    let chars: Vec<char> = content.chars().collect();
    let build = |keep: usize| -> String {
        let head = keep.div_ceil(2);
        let tail = keep / 2;
        let mut out: String = chars[..head].iter().collect();
        out.push('\u{2026}');
        out.extend(chars[chars.len() - tail..].iter());
        out
    };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if widgets::text_width(&build(mid), font, size) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    build(lo)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(q: &str) -> Vec<String> {
        search_words(q)
    }

    #[test]
    fn int_validator_matches_qt() {
        assert_eq!(int_validate("", 1, 25), Validity::Intermediate);
        assert_eq!(int_validate("5", 1, 25), Validity::Acceptable);
        assert_eq!(int_validate("0", 1, 25), Validity::Intermediate);
        assert_eq!(int_validate("30", 1, 25), Validity::Intermediate);
        assert_eq!(int_validate("300", 1, 25), Validity::Invalid);
        assert_eq!(int_validate("-1", 1, 25), Validity::Invalid);
        assert_eq!(int_validate("+", 1, 25), Validity::Intermediate);
        assert_eq!(int_validate("+7", 1, 25), Validity::Acceptable);
        assert_eq!(int_validate("1a", 1, 25), Validity::Invalid);
        assert_eq!(int_validate("90", 1024, 65535), Validity::Intermediate);
        assert_eq!(int_validate("9000", 1024, 65535), Validity::Acceptable);
        assert_eq!(int_validate("99999", 1024, 65535), Validity::Intermediate);
        assert_eq!(int_validate("100000", 1024, 65535), Validity::Invalid);
    }

    #[test]
    fn parses_like_parse_int() {
        assert_eq!(parse_int("+12"), Some(12));
        assert_eq!(parse_int("9000"), Some(9000));
        assert_eq!(parse_int(""), None);
    }

    #[test]
    fn numbers_group_after_four_digits() {
        assert_eq!(format_number(2000.0), "2000");
        assert_eq!(format_number(10000.0), "10 000");
        assert_eq!(format_number(100.0), "100");
        assert_eq!(format_number(1234567.0), "1 234 567");
    }

    #[test]
    fn dir_lines_mark_missing() {
        let dirs = vec![
            Dir {
                path: "/a".into(),
                exists: true,
            },
            Dir {
                path: "/b".into(),
                exists: false,
            },
        ];
        assert_eq!(dir_lines(&dirs), "/a\n/b  (missing)");
    }

    #[test]
    fn shortcut_status_texts() {
        assert_eq!(shortcut_status("off"), None);
        assert_eq!(
            shortcut_status("active"),
            Some(("Registered with the desktop.".into(), false))
        );
        let (text, bad) = shortcut_status("unavailable: no portal").unwrap();
        assert!(bad);
        assert!(text.starts_with("Not available: no portal. Bind"));
    }

    #[test]
    fn empty_search_shows_everything() {
        let texts = vec!["a".to_string(), String::new()];
        assert_eq!(filter_section("General", "", true, &texts, &[]), (true, vec![true, true]));
    }

    #[test]
    fn label_match_shows_all_rows() {
        let texts = vec!["x".to_string(), String::new(), "y".to_string()];
        assert_eq!(
            filter_section("Graph", "", true, &texts, &words("gra")),
            (true, vec![true, true, true])
        );
    }

    #[test]
    fn rows_filter_with_dividers_between_matches() {
        let texts = vec![
            "tray minimized".to_string(),
            String::new(),
            "close tray".to_string(),
            String::new(),
            "rules".to_string(),
            String::new(),
            "tray again".to_string(),
        ];
        let (any, shown) = filter_section("General", "", true, &texts, &words("TRAY"));
        assert!(any);
        assert_eq!(shown, vec![true, true, true, false, false, true, true]);
    }

    #[test]
    fn unfiltered_sections_match_as_a_whole() {
        let texts = vec!["Current: live".to_string(), "studio live".to_string()];
        let (any, shown) = filter_section("Session", "Switching", false, &texts, &words("studio"));
        assert!(any);
        assert_eq!(shown, vec![true, true]);
        let (none, _) = filter_section("Session", "Switching", false, &texts, &words("nothing"));
        assert!(!none);
    }

    #[test]
    fn plugin_format_descriptions() {
        let mut f = PluginFormat {
            label: "LV2".into(),
            env_var: "LV2_PATH".into(),
            ..PluginFormat::default()
        };
        assert_eq!(f.description(), "Also search the standard LV2 locations.");
        f.env_replaces_standard = true;
        assert_eq!(
            f.description(),
            "$LV2_PATH is set, so it is searched instead of the standard locations."
        );
        f.standard_overridden = true;
        assert!(f.description().starts_with("Standard locations are off"));
    }
}
