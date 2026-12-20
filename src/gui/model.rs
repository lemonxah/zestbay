use std::cmp::Ordering;

use super::graph::types::PortData;

pub fn pref_f32(prefs: &serde_json::Value, key: &str) -> Option<f32> {
    prefs.get(key).and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).map(|v| v as f32)
}

pub fn pref_bool(prefs: &serde_json::Value, key: &str) -> Option<bool> {
    prefs.get(key).and_then(|v| match v {
        serde_json::Value::Bool(b) => Some(*b),
        serde_json::Value::String(s) => Some(s == "true"),
        serde_json::Value::Number(n) => Some(n.as_f64().unwrap_or(0.0) != 0.0),
        _ => None,
    })
}

pub fn port_order(a: &PortData, b: &PortData) -> Ordering {
    let am = a.media_type != "Midi";
    let bm = b.media_type != "Midi";
    am.cmp(&bm).then_with(|| natural_cmp(a.sort_key(), b.sort_key()))
}

fn js_split_digits(s: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut in_digit = false;
    for (i, c) in s.char_indices() {
        let d = c.is_ascii_digit();
        if d != in_digit {
            parts.push(&s[start..i]);
            start = i;
            in_digit = d;
        }
    }
    parts.push(&s[start..]);
    if in_digit {
        parts.push("");
    }
    parts
}

fn js_parse_int(s: &str) -> Option<f64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<f64>().ok()
}

fn js_str_cmp(a: &str, b: &str) -> Ordering {
    a.encode_utf16().cmp(b.encode_utf16())
}

pub fn natural_cmp(a: &str, b: &str) -> Ordering {
    let ax = js_split_digits(a);
    let bx = js_split_digits(b);
    for (x, y) in ax.iter().zip(bx.iter()) {
        let ord = match (js_parse_int(x), js_parse_int(y)) {
            (Some(xn), Some(yn)) => xn.partial_cmp(&yn).unwrap_or(Ordering::Equal),
            _ => js_str_cmp(x, y),
        };
        if ord != Ordering::Equal {
            return ord;
        }
    }
    ax.len().cmp(&bx.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_matches_the_js_capture_split() {
        assert_eq!(js_split_digits("abc12"), vec!["abc", "12", ""]);
        assert_eq!(js_split_digits("12ab"), vec!["", "12", "ab"]);
        assert_eq!(js_split_digits("plain"), vec!["plain"]);
    }

    #[test]
    fn natural_order_sorts_numbers_by_value() {
        assert_eq!(natural_cmp("FL 2", "FL 10"), Ordering::Less);
        assert_eq!(natural_cmp("in 10", "in 9"), Ordering::Greater);
        assert_eq!(natural_cmp("a", "a"), Ordering::Equal);
        assert_eq!(natural_cmp("a", "a1"), Ordering::Less);
    }

    #[test]
    fn midi_ports_sort_first() {
        let audio = PortData { name: "a".into(), media_type: "Audio".into(), ..Default::default() };
        let midi = PortData { name: "z".into(), media_type: "Midi".into(), ..Default::default() };
        assert_eq!(port_order(&midi, &audio), Ordering::Less);
    }
}
