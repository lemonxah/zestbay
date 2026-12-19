use std::cmp::Ordering;

use serde_json::Value;

pub const FORMATS: [&str; 7] = ["All", "LV2", "VST2", "VST3", "CLAP", "LADSPA", "Subgraphs"];
pub const TEMPLATES_FORMAT: &str = "Subgraphs";

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Entry {
    pub is_template: bool,
    pub uri: String,
    pub name: String,
    pub category: String,
    pub author: String,
    pub format: String,
    pub audio_in: String,
    pub audio_out: String,
    pub control_in: f64,
    pub control_in_text: String,
    pub has_ui: Option<bool>,
    pub ui_twin_format: String,
    pub ui_twin_name: String,
    pub file: String,
    pub inputs: String,
    pub outputs: String,
    pub device: bool,
    pub plugins: Vec<String>,
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Bool(b)) => b.to_string(),
        _ => String::new(),
    }
}

fn number(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::Bool(true)) => 1.0,
        Some(Value::String(s)) => s.trim().parse().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn truthy(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
        _ => false,
    }
}

pub fn js_number(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else if n.fract() == 0.0 && n.abs() < 1e15 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}

fn count_text(v: &Value, key: &str) -> String {
    js_number(number(v, key))
}

fn strings(v: &Value, key: &str) -> Vec<String> {
    match v.get(key) {
        Some(Value::Array(items)) => items
            .iter()
            .map(|i| match i {
                Value::String(s) => s.clone(),
                Value::Null => String::new(),
                other => other.to_string(),
            })
            .collect(),
        _ => Vec::new(),
    }
}

pub fn parse_plugins(json: &str) -> Vec<Entry> {
    let list: Vec<Value> = serde_json::from_str(json).unwrap_or_default();
    list.iter()
        .filter(|p| p.get("compatible") != Some(&Value::Bool(false)))
        .map(|p| Entry {
            is_template: false,
            uri: text(p, "uri"),
            name: text(p, "name"),
            category: text(p, "category"),
            author: text(p, "author"),
            format: text(p, "format"),
            audio_in: count_text(p, "audioIn"),
            audio_out: count_text(p, "audioOut"),
            control_in: number(p, "controlIn"),
            control_in_text: count_text(p, "controlIn"),
            has_ui: p.get("hasUi").and_then(Value::as_bool),
            ui_twin_format: text(p, "uiTwinFormat"),
            ui_twin_name: text(p, "uiTwinName"),
            ..Entry::default()
        })
        .collect()
}

pub fn parse_templates(json: &str) -> Vec<Entry> {
    let list: Vec<Value> = serde_json::from_str(json).unwrap_or_default();
    list.iter()
        .map(|t| Entry {
            is_template: true,
            name: text(t, "name"),
            file: text(t, "file"),
            inputs: count_text(t, "inputs"),
            outputs: count_text(t, "outputs"),
            device: truthy(t, "asSink") || truthy(t, "asSource"),
            plugins: strings(t, "plugins"),
            ..Entry::default()
        })
        .collect()
}

impl Entry {
    pub fn format_or_default(&self) -> &str {
        if self.format.is_empty() { "LV2" } else { &self.format }
    }

    pub fn category_or_other(&self) -> &str {
        if self.category.is_empty() { "Other" } else { &self.category }
    }

    pub fn badge_text(&self) -> &str {
        if self.is_template { "SUBGRAPH" } else { self.format_or_default() }
    }

    pub fn meta_text(&self) -> String {
        if self.is_template {
            return self.plugins.join(" \u{2192} ");
        }
        let mut parts: Vec<&str> = Vec::new();
        if !self.category.is_empty() {
            parts.push(&self.category);
        }
        if !self.author.is_empty() {
            parts.push(&self.author);
        }
        parts.join(" \u{b7} ")
    }

    pub fn ports_text(&self) -> String {
        if self.is_template {
            let mut parts = vec![format!("{} in", self.inputs), format!("{} out", self.outputs)];
            if self.device {
                parts.push("device".into());
            }
            return parts.join(" \u{b7} ");
        }
        let mut parts = vec![format!("{} in", self.audio_in), format!("{} out", self.audio_out)];
        if self.control_in > 0.0 {
            parts.push(format!("{} controls", self.control_in_text));
        }
        parts.join(" \u{b7} ")
    }

    pub fn ui_badge(&self) -> Option<String> {
        if self.has_ui != Some(false) {
            return None;
        }
        Some(if self.ui_twin_format.is_empty() {
            "no UI".into()
        } else {
            format!("UI in {} version", self.ui_twin_format)
        })
    }

    pub fn ui_tooltip(&self) -> String {
        if self.ui_twin_format.is_empty() {
            return String::new();
        }
        let format = if self.format.is_empty() { "This" } else { &self.format };
        format!(
            "{format} plugins have no UI. \u{201c}{}\u{201d} is the {} build of this plugin and has one.",
            self.ui_twin_name, self.ui_twin_format
        )
    }
}

pub fn categories(plugins: &[Entry]) -> Vec<String> {
    let mut set: Vec<String> = plugins.iter().map(|p| p.category_or_other().to_string()).collect();
    set.sort();
    set.dedup();
    let mut cats = vec!["All".to_string()];
    cats.extend(set);
    cats
}

fn rank(c: char) -> u8 {
    if c.is_alphabetic() {
        2
    } else if c.is_numeric() {
        1
    } else {
        0
    }
}

pub fn locale_cmp(a: &str, b: &str) -> Ordering {
    let primary = a
        .chars()
        .flat_map(char::to_lowercase)
        .map(|c| (rank(c), c))
        .cmp(b.chars().flat_map(char::to_lowercase).map(|c| (rank(c), c)));
    if primary != Ordering::Equal {
        return primary;
    }
    for (x, y) in a.chars().zip(b.chars()) {
        if x != y {
            let (xl, yl) = (x.is_lowercase(), y.is_lowercase());
            if xl != yl {
                return if xl { Ordering::Less } else { Ordering::Greater };
            }
            return x.cmp(&y);
        }
    }
    a.chars().count().cmp(&b.chars().count())
}

pub fn filter_plugins(plugins: &[Entry], format: &str, category: &str, query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    let mut result: Vec<usize> = plugins
        .iter()
        .enumerate()
        .filter(|(_, p)| format == "All" || p.format_or_default() == format)
        .filter(|(_, p)| category == "All" || p.category_or_other() == category)
        .filter(|(_, p)| {
            query.is_empty()
                || p.name.to_lowercase().contains(&query)
                || p.author.to_lowercase().contains(&query)
                || p.category.to_lowercase().contains(&query)
                || p.uri.to_lowercase().contains(&query)
        })
        .map(|(i, _)| i)
        .collect();
    result.sort_by(|a, b| locale_cmp(&plugins[*a].name, &plugins[*b].name));
    result
}

pub fn filter_templates(templates: &[Entry], query: &str) -> Vec<usize> {
    let query = query.to_lowercase();
    templates
        .iter()
        .enumerate()
        .filter(|(_, t)| {
            query.is_empty() || format!("{} {}", t.name, t.plugins.join(" ")).to_lowercase().contains(&query)
        })
        .map(|(i, _)| i)
        .collect()
}

pub fn count_label(showing_templates: bool, shown: usize, total: usize) -> String {
    if showing_templates {
        format!("{shown} of {total} subgraphs")
    } else {
        format!("{shown} of {total} plugins")
    }
}

pub fn empty_text(showing_templates: bool, templates: usize, scanning: bool, plugins: usize) -> &'static str {
    if showing_templates {
        if templates == 0 {
            "No saved subgraphs yet.\nRight-click a subgraph and choose Save as template\u{2026}"
        } else {
            "No subgraphs match"
        }
    } else if scanning {
        "Discovering plugins\u{2026}"
    } else if plugins == 0 {
        "No plugins found"
    } else {
        "No plugins match the current filters"
    }
}

pub fn rescan_label(rescanning: bool, progress: f64) -> String {
    if rescanning {
        format!("Rescanning\u{2026} {}%", js_number((progress * 100.0).floor()))
    } else {
        "Rescan".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(name: &str, format: &str, category: &str) -> Entry {
        Entry {
            name: name.into(),
            format: format.into(),
            category: category.into(),
            uri: format!("urn:{name}"),
            ..Entry::default()
        }
    }

    #[test]
    fn parses_and_drops_incompatible_plugins() {
        let json = r#"[
            {"uri":"a","name":"Alpha","category":"Delay","author":"X","audioIn":2,"audioOut":2,"controlIn":5,"compatible":true,"hasUi":false,"format":"VST2","uiTwinFormat":"VST3","uiTwinName":"Alpha 3"},
            {"uri":"b","name":"Beta","compatible":false},
            {"uri":"c","name":"Gamma","category":null}
        ]"#;
        let list = parse_plugins(json);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].ports_text(), "2 in \u{b7} 2 out \u{b7} 5 controls");
        assert_eq!(list[0].meta_text(), "Delay \u{b7} X");
        assert_eq!(list[0].ui_badge().as_deref(), Some("UI in VST3 version"));
        assert_eq!(
            list[0].ui_tooltip(),
            "VST2 plugins have no UI. \u{201c}Alpha 3\u{201d} is the VST3 build of this plugin and has one."
        );
        assert_eq!(list[1].ports_text(), "0 in \u{b7} 0 out");
        assert_eq!(list[1].badge_text(), "LV2");
        assert_eq!(list[1].ui_badge(), None);
        assert!(parse_plugins("not json").is_empty());
    }

    #[test]
    fn parses_templates() {
        let json = r#"[{"file":"a.json","name":"Chain","inputs":2,"outputs":2,"asSink":true,"asSource":false,"plugins":["EQ","Comp"]}]"#;
        let list = parse_templates(json);
        assert!(list[0].is_template);
        assert_eq!(list[0].meta_text(), "EQ \u{2192} Comp");
        assert_eq!(list[0].ports_text(), "2 in \u{b7} 2 out \u{b7} device");
        assert_eq!(list[0].badge_text(), "SUBGRAPH");
    }

    #[test]
    fn categories_are_sorted_with_all_first() {
        let list = vec![plugin("a", "LV2", "Reverb"), plugin("b", "LV2", ""), plugin("c", "LV2", "Delay")];
        assert_eq!(categories(&list), vec!["All", "Delay", "Other", "Reverb"]);
    }

    #[test]
    fn filters_by_format_category_and_query_and_sorts() {
        let list = vec![
            plugin("zeta", "", "Delay"),
            plugin("Alpha", "VST3", "Delay"),
            plugin("beta", "LV2", ""),
        ];
        assert_eq!(filter_plugins(&list, "All", "All", ""), vec![1, 2, 0]);
        assert_eq!(filter_plugins(&list, "LV2", "All", ""), vec![2, 0]);
        assert_eq!(filter_plugins(&list, "All", "Other", ""), vec![2]);
        assert_eq!(filter_plugins(&list, "All", "All", "DEL"), vec![1, 0]);
        assert_eq!(filter_plugins(&list, "All", "All", "urn:b"), vec![2]);
    }

    #[test]
    fn filters_templates_by_name_and_plugins() {
        let json = r#"[{"file":"a","name":"Vocal","plugins":["EQ"]},{"file":"b","name":"Drums","plugins":["Gate"]}]"#;
        let list = parse_templates(json);
        assert_eq!(filter_templates(&list, "gate"), vec![1]);
        assert_eq!(filter_templates(&list, ""), vec![0, 1]);
    }

    #[test]
    fn locale_compare_matches_js_order() {
        let mut names = vec!["beta", "Alpha", "alpha", "_x", "2band", "Zed"];
        names.sort_by(|a, b| locale_cmp(a, b));
        assert_eq!(names, vec!["_x", "2band", "alpha", "Alpha", "beta", "Zed"]);
    }

    #[test]
    fn labels() {
        assert_eq!(count_label(false, 3, 10), "3 of 10 plugins");
        assert_eq!(count_label(true, 1, 2), "1 of 2 subgraphs");
        assert_eq!(rescan_label(true, 0.426), "Rescanning\u{2026} 42%");
        assert_eq!(rescan_label(false, 0.5), "Rescan");
        assert_eq!(empty_text(false, 0, true, 0), "Discovering plugins\u{2026}");
        assert_eq!(empty_text(false, 0, false, 0), "No plugins found");
        assert_eq!(empty_text(false, 0, false, 3), "No plugins match the current filters");
        assert_eq!(empty_text(true, 2, false, 3), "No subgraphs match");
        assert_eq!(js_number(2.0), "2");
        assert_eq!(js_number(1.5), "1.5");
    }
}
