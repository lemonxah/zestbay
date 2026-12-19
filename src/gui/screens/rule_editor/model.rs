use serde::Deserialize;
use serde_json::Value;

use crate::gui::widgets::Tone;

pub const NODE_TYPES: [&str; 7] = ["Any", "Sink", "Source", "App Out", "App In", "Duplex", "Plugin"];

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Rule {
    pub id: String,
    pub source_pattern: String,
    pub source_type: String,
    pub target_pattern: String,
    pub target_type: String,
    pub source_label: String,
    pub target_label: String,
    pub enabled: bool,
    pub action: String,
    pub port_mappings: Vec<Value>,
}

impl Rule {
    pub fn is_block(&self) -> bool {
        self.action == "block"
    }

    pub fn source_name(&self) -> &str {
        if self.source_pattern.is_empty() {
            &self.source_label
        } else {
            &self.source_pattern
        }
    }

    pub fn target_name(&self) -> &str {
        if self.target_pattern.is_empty() {
            &self.target_label
        } else {
            &self.target_pattern
        }
    }

    pub fn mapping_label(&self) -> String {
        let n = self.port_mappings.len();
        if n > 0 {
            format!("{n} port mapping{}", if n != 1 { "s" } else { "" })
        } else if self.is_block() {
            String::from("never connected")
        } else {
            String::from("heuristic matching")
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct NodeName {
    pub name: String,
    #[serde(rename = "type")]
    pub node_type: String,
}

impl NodeName {
    pub fn label(&self) -> String {
        if self.node_type.is_empty() {
            self.name.clone()
        } else {
            format!("{} · {}", self.name, self.node_type)
        }
    }

    pub fn type_index(&self) -> Option<usize> {
        NODE_TYPES.iter().position(|t| *t == self.node_type)
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Backup {
    pub filename: String,
    pub name: String,
    pub date: String,
    pub rule_count: u64,
}

impl Backup {
    pub fn title(&self) -> &str {
        if self.name.is_empty() {
            &self.date
        } else {
            &self.name
        }
    }

    pub fn detail(&self) -> String {
        let prefix = if self.name.is_empty() {
            String::new()
        } else {
            format!("{} · ", self.date)
        };
        format!("{prefix}{} rules", self.rule_count)
    }
}

pub fn filter_indices(rules: &[Rule], text: &str) -> Vec<usize> {
    let q = text.trim().to_lowercase();
    rules
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            if q.is_empty() {
                return true;
            }
            let hay = format!(
                "{} {} {} {}{}",
                r.source_pattern,
                r.source_label,
                r.target_pattern,
                r.target_label,
                if r.is_block() { " blocked" } else { "" }
            )
            .to_lowercase();
            hay.contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

pub fn type_tone(t: &str) -> Tone {
    match t {
        "Source" | "Duplex" => Tone::Teal,
        "Sink" => Tone::Blue,
        "Plugin" => Tone::Violet,
        "App Out" | "App In" => Tone::Orange,
        _ => Tone::Neutral,
    }
}

pub fn shows_type(t: &str) -> bool {
    !t.is_empty() && t != "Any"
}

pub fn enabled_count(rules: &[Rule]) -> usize {
    rules.iter().filter(|r| r.enabled).count()
}

pub fn connect_rule_count(rules: &[Rule]) -> usize {
    rules.iter().filter(|r| !r.is_block()).count()
}

pub fn count_label(total: usize, shown: usize, filter: &str, enabled: usize) -> String {
    let plural = if total != 1 { "s" } else { "" };
    let head = if filter.trim().is_empty() {
        format!("{total} rule{plural}")
    } else {
        format!("{shown} of {total} rule{plural}")
    };
    format!("{head} · {enabled} enabled")
}

pub fn empty_text(total: usize, filter: &str) -> String {
    if total == 0 {
        String::from(
            "No rules yet.\nConnect some ports to create rules automatically, or use \u{201c}Add rule\u{201d} below.",
        )
    } else {
        format!("No rules match \u{201c}{}\u{201d}.", filter.trim())
    }
}

pub fn snapshot_body(connect_rules: usize) -> String {
    format!(
        "This will delete your connect rules ({connect_rules}) and replace them with rules based on the connections currently active on the graph. Block rules are kept.\n\nThis cannot be undone."
    )
}

pub fn restore_body(rules: usize) -> String {
    format!(
        "This will replace all current rules ({rules}) with the rules from the selected backup.\n\nThis cannot be undone."
    )
}

pub fn backups_caption(n: usize) -> String {
    if n > 0 {
        format!("{n} backup{} saved", if n != 1 { "s" } else { "" })
    } else {
        String::from("No backups yet. Use \u{201c}Save backup\u{2026}\u{201d} to create one.")
    }
}

pub fn action_caption(block: bool) -> &'static str {
    if block {
        "Block: the source can never be connected to the target, by rules, the default node or by hand. Patterns match node names; * is a wildcard."
    } else {
        "Connect: the source is connected to the target whenever both exist. Patterns match node names; * is a wildcard."
    }
}

pub fn type_argument(index: usize) -> String {
    match NODE_TYPES.get(index) {
        Some(&"Any") | None => String::new(),
        Some(t) => t.to_string(),
    }
}

pub fn name_widths(name_space: f32, src: f32, tgt: f32) -> (f32, f32) {
    let src_w = src.min((name_space / 2.0).max(name_space - tgt));
    let tgt_w = tgt.min((name_space / 2.0).max(name_space - src));
    (src_w.max(0.0), tgt_w.max(0.0))
}

pub fn backups_card_height(count: usize, row: f32, window_height: f32) -> f32 {
    (count as f32 * row).min((row * 2.0).max(window_height - 360.0)) + 2.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rule(src: &str, tgt: &str, action: &str) -> Rule {
        Rule {
            id: format!("{src}-{tgt}"),
            source_pattern: src.into(),
            target_pattern: tgt.into(),
            action: action.into(),
            enabled: true,
            ..Rule::default()
        }
    }

    #[test]
    fn filter_matches_patterns_labels_and_blocked() {
        let mut rules = vec![rule("Firefox", "Speakers", "connect"), rule("Mic", "Discord", "block")];
        rules[0].target_label = "Built-in Audio".into();
        assert_eq!(filter_indices(&rules, ""), vec![0, 1]);
        assert_eq!(filter_indices(&rules, "   "), vec![0, 1]);
        assert_eq!(filter_indices(&rules, " FIRE "), vec![0]);
        assert_eq!(filter_indices(&rules, "built-in"), vec![0]);
        assert_eq!(filter_indices(&rules, "blocked"), vec![1]);
        assert!(filter_indices(&rules, "nothing").is_empty());
    }

    #[test]
    fn counts_and_labels() {
        let mut rules = vec![rule("a", "b", "connect"), rule("c", "d", "block"), rule("e", "f", "connect")];
        rules[2].enabled = false;
        assert_eq!(enabled_count(&rules), 2);
        assert_eq!(connect_rule_count(&rules), 2);
        assert_eq!(count_label(3, 3, "", 2), "3 rules · 2 enabled");
        assert_eq!(count_label(1, 1, " ", 1), "1 rule · 1 enabled");
        assert_eq!(count_label(3, 1, "a", 2), "1 of 3 rules · 2 enabled");
        assert_eq!(count_label(1, 0, "x", 0), "0 of 1 rule · 0 enabled");
    }

    #[test]
    fn rule_texts() {
        let mut r = rule("", "", "connect");
        r.source_label = "Src".into();
        r.target_label = "Tgt".into();
        assert_eq!(r.source_name(), "Src");
        assert_eq!(r.target_name(), "Tgt");
        assert_eq!(r.mapping_label(), "heuristic matching");
        r.action = "block".into();
        assert_eq!(r.mapping_label(), "never connected");
        r.port_mappings = vec![Value::Null];
        assert_eq!(r.mapping_label(), "1 port mapping");
        r.port_mappings.push(Value::Null);
        assert_eq!(r.mapping_label(), "2 port mappings");
    }

    #[test]
    fn tones_and_types() {
        assert_eq!(type_tone("Source"), Tone::Teal);
        assert_eq!(type_tone("Duplex"), Tone::Teal);
        assert_eq!(type_tone("Sink"), Tone::Blue);
        assert_eq!(type_tone("Plugin"), Tone::Violet);
        assert_eq!(type_tone("App In"), Tone::Orange);
        assert_eq!(type_tone("Any"), Tone::Neutral);
        assert!(!shows_type("Any"));
        assert!(!shows_type(""));
        assert!(shows_type("Sink"));
        assert_eq!(type_argument(0), "");
        assert_eq!(type_argument(3), "App Out");
        assert_eq!(type_argument(99), "");
    }

    #[test]
    fn empty_and_dialog_texts() {
        assert!(empty_text(0, "x").starts_with("No rules yet.\n"));
        assert_eq!(empty_text(2, " fx "), "No rules match \u{201c}fx\u{201d}.");
        assert_eq!(backups_caption(1), "1 backup saved");
        assert_eq!(backups_caption(3), "3 backups saved");
        assert!(backups_caption(0).starts_with("No backups yet."));
        assert!(snapshot_body(4).contains("connect rules (4)"));
        assert!(restore_body(7).contains("current rules (7)"));
    }

    #[test]
    fn backup_texts() {
        let mut b = Backup {
            filename: "f.json".into(),
            name: String::new(),
            date: "2026-01-02 03:04:05".into(),
            rule_count: 5,
        };
        assert_eq!(b.title(), "2026-01-02 03:04:05");
        assert_eq!(b.detail(), "5 rules");
        b.name = "Before".into();
        assert_eq!(b.title(), "Before");
        assert_eq!(b.detail(), "2026-01-02 03:04:05 · 5 rules");
    }

    #[test]
    fn node_name_labels() {
        let n = NodeName {
            name: "Firefox".into(),
            node_type: "App Out".into(),
        };
        assert_eq!(n.label(), "Firefox · App Out");
        assert_eq!(n.type_index(), Some(3));
        let u = NodeName {
            name: "X".into(),
            node_type: "Unknown".into(),
        };
        assert_eq!(u.type_index(), None);
        assert_eq!(NodeName::default().label(), "");
    }

    #[test]
    fn widths_share_space() {
        assert_eq!(name_widths(200.0, 50.0, 60.0), (50.0, 60.0));
        assert_eq!(name_widths(100.0, 80.0, 30.0), (70.0, 30.0));
        assert_eq!(name_widths(100.0, 80.0, 90.0), (50.0, 50.0));
        assert_eq!(name_widths(0.0, 10.0, 10.0), (0.0, 0.0));
    }

    #[test]
    fn backups_height() {
        assert_eq!(backups_card_height(1, 52.0, 780.0), 54.0);
        assert_eq!(backups_card_height(100, 52.0, 780.0), 422.0);
        assert_eq!(backups_card_height(100, 52.0, 420.0), 106.0);
    }

    #[test]
    fn parses_controller_json() {
        let rules: Vec<Rule> = serde_json::from_str(
            r#"[{"id":"r1","sourcePattern":"A","sourceType":"Any","targetPattern":"B","targetType":"Sink","sourceLabel":"A","targetLabel":"B","enabled":true,"action":"connect","portMappings":[{"outputPort":"o","inputPort":"i"}]}]"#,
        )
        .unwrap();
        assert_eq!(rules[0].id, "r1");
        assert_eq!(rules[0].target_type, "Sink");
        assert_eq!(rules[0].port_mappings.len(), 1);
        let backups: Vec<Backup> =
            serde_json::from_str(r#"[{"filename":"a.json","name":"","date":"d","ruleCount":3}]"#).unwrap();
        assert_eq!(backups[0].rule_count, 3);
        let names: Vec<NodeName> =
            serde_json::from_str(r#"[{"name":"n","type":"Sink","mediaType":"Audio"}]"#).unwrap();
        assert_eq!(names[0].node_type, "Sink");
    }
}
