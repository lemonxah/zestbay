use serde::{Deserialize, Serialize};

use crate::pipewire::{Node, NodeType, ObjectId};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct PortMapping {
    pub output_port_name: String,
    pub input_port_name: String,
}

#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq, Eq)]
pub enum RuleAction {
    #[default]
    Connect,
    Block,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AutoConnectRule {
    pub id: String,
    pub source_pattern: String,
    pub source_node_type: Option<NodeType>,
    pub target_pattern: String,
    pub target_node_type: Option<NodeType>,
    pub target_node_id: Option<ObjectId>,
    #[serde(default)]
    pub port_mappings: Vec<PortMapping>,
    pub enabled: bool,
    #[serde(default)]
    pub action: RuleAction,
}

impl AutoConnectRule {
    pub fn new(
        source_pattern: impl Into<String>,
        source_node_type: Option<NodeType>,
        target_pattern: impl Into<String>,
        target_node_type: Option<NodeType>,
        target_node_id: Option<ObjectId>,
    ) -> Self {
        Self {
            id: uuid_simple(),
            source_pattern: source_pattern.into(),
            source_node_type,
            target_pattern: target_pattern.into(),
            target_node_type,
            target_node_id,
            port_mappings: Vec::new(),
            enabled: true,
            action: RuleAction::Connect,
        }
    }

    pub fn with_action(mut self, action: RuleAction) -> Self {
        self.action = action;
        self
    }

    pub fn is_block(&self) -> bool {
        self.action == RuleAction::Block
    }

    pub fn covers_ports(&self, output_port_name: &str, input_port_name: &str) -> bool {
        self.port_mappings.is_empty()
            || self
                .port_mappings
                .iter()
                .any(|m| m.output_port_name == output_port_name && m.input_port_name == input_port_name)
    }

    pub fn add_port_mapping(&mut self, output_port_name: String, input_port_name: String) -> bool {
        let mapping = PortMapping {
            output_port_name,
            input_port_name,
        };
        if !self.port_mappings.contains(&mapping) {
            self.port_mappings.push(mapping);
            true
        } else {
            false
        }
    }

    pub fn matches_source(&self, node: &Node) -> bool {
        if let Some(expected) = self.source_node_type
            && node.node_type != Some(expected)
        {
            return false;
        }
        pattern_matches_node(&self.source_pattern, node)
    }

    pub fn matches_target(&self, node: &Node) -> bool {
        if let Some(expected_id) = self.target_node_id
            && node.id == expected_id
        {
            return true;
        }

        if let Some(expected) = self.target_node_type
            && node.node_type != Some(expected)
        {
            return false;
        }
        pattern_matches_node(&self.target_pattern, node)
    }

    pub fn target_label(&self) -> String {
        let type_str = self
            .target_node_type
            .map(|t| format!(" [{}]", node_type_label(t)))
            .unwrap_or_default();
        let ports_str = if self.port_mappings.is_empty() {
            String::new()
        } else {
            format!(" ({} ports)", self.port_mappings.len())
        };
        format!("{}{}{}", self.target_pattern, type_str, ports_str)
    }

    pub fn source_label(&self) -> String {
        let type_str = self
            .source_node_type
            .map(|t| format!(" [{}]", node_type_label(t)))
            .unwrap_or_default();
        format!("{}{}", self.source_pattern, type_str)
    }
}

pub fn node_type_label(nt: NodeType) -> &'static str {
    match nt {
        NodeType::Sink => "Sink",
        NodeType::Source => "Source",
        NodeType::StreamOutput => "App Out",
        NodeType::StreamInput => "App In",
        NodeType::Duplex => "Duplex",
        NodeType::Plugin => "Plugin",
    }
}

pub fn pattern_matches_node(pattern: &str, node: &Node) -> bool {
    pattern_matches(pattern, &node.full_name())
}

pub fn pattern_matches(pattern: &str, text: &str) -> bool {
    if pattern == "*" {
        return true;
    }

    if !pattern.contains('*') && !pattern.contains('?') {
        return text == pattern;
    }

    let pattern_bytes = pattern.as_bytes();
    let text_bytes = text.as_bytes();
    let m = pattern_bytes.len();
    let n = text_bytes.len();

    let mut dp = vec![vec![false; n + 1]; m + 1];
    dp[0][0] = true;

    for i in 1..=m {
        if pattern_bytes[i - 1] == b'*' {
            dp[i][0] = dp[i - 1][0];
        }
    }

    for i in 1..=m {
        for j in 1..=n {
            if pattern_bytes[i - 1] == b'*' {
                dp[i][j] = dp[i - 1][j] || dp[i][j - 1];
            } else if pattern_bytes[i - 1] == b'?' || pattern_bytes[i - 1] == text_bytes[j - 1] {
                dp[i][j] = dp[i - 1][j - 1];
            }
        }
    }

    dp[m][n]
}

pub fn uuid_simple() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};
    let duration = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}{:x}", duration.as_secs(), duration.subsec_nanos())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: ObjectId, name: &str, node_type: NodeType) -> Node {
        Node {
            id,
            name: name.into(),
            description: name.into(),
            media_type: None,
            node_type: Some(node_type),
            is_virtual: false,
            is_jack: false,
            is_bridge: false,
            ready: true,
            subgraph: None,
            vdev_id: None,
            link_group: None,
            media_name: String::new(),
            volume: None,
            hw_volume: None,
            device_id: None,
        }
    }

    #[test]
    fn rules_match_full_node_name_once_it_has_a_media_name() {
        let mut node = node(1, "Firefox", NodeType::StreamOutput);
        assert!(pattern_matches_node("Firefox", &node));
        assert!(!pattern_matches_node("Firefox \u{2014} *YouTube", &node));

        node.media_name = "Lofi Radio - YouTube".into();
        assert!(!pattern_matches_node("Firefox", &node));
        assert!(pattern_matches_node("Firefox*", &node));
        assert!(pattern_matches_node("Firefox \u{2014} *YouTube", &node));
        assert!(pattern_matches_node("*Lofi*", &node));
        assert!(!pattern_matches_node("Firefox \u{2014} *Twitch", &node));
    }

    #[test]
    fn test_pattern_matching() {
        assert!(pattern_matches("Firefox", "Firefox"));
        assert!(!pattern_matches("Firefox", "Firefox on YouTube"));
        assert!(!pattern_matches("Chromium", "Chromium Sink"));
        assert!(!pattern_matches("Chromium Sink", "Chromium"));

        assert!(pattern_matches("*", "anything"));

        assert!(pattern_matches("Fire*", "Firefox"));
        assert!(pattern_matches("*fox", "Firefox"));
        assert!(pattern_matches("Firefox*", "Firefox on YouTube"));
        assert!(pattern_matches("*Chromium*", "Chromium Sink"));
        assert!(!pattern_matches("Chrome", "Firefox"));
    }

    #[test]
    fn test_rule_matching_source() {
        let rule = AutoConnectRule::new(
            "Firefox*",
            Some(NodeType::StreamOutput),
            "Headphones",
            Some(NodeType::Sink),
            Some(42),
        );
        assert!(rule.matches_source(&node(1, "Firefox", NodeType::StreamOutput)));
        assert!(rule.matches_source(&node(1, "Firefox on YouTube", NodeType::StreamOutput)));
        assert!(!rule.matches_source(&node(1, "Firefox", NodeType::StreamInput)));
        assert!(!rule.matches_source(&node(1, "Chrome", NodeType::StreamOutput)));
    }

    #[test]
    fn test_rule_matching_target() {
        let rule = AutoConnectRule::new(
            "Firefox*",
            Some(NodeType::StreamOutput),
            "Headphones",
            Some(NodeType::Sink),
            Some(42),
        );
        assert!(rule.matches_target(&node(42, "Headphones", NodeType::Sink)));
        assert!(rule.matches_target(&node(42, "Speakers", NodeType::Source)));
        assert!(rule.matches_target(&node(99, "Headphones", NodeType::Sink)));
        assert!(!rule.matches_target(&node(99, "Headphones", NodeType::Source)));
    }
}
