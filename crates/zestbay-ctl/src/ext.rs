use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{CallError, Request, Response};

pub const PROTOCOL: u32 = 1;
pub const FEATURES: &[&str] = &["request-id", "notify", "menu", "node-menu", "actions", "events", "market"];
pub const EXTENSION_ENV: &str = "ZESTBAY_EXTENSION";
pub const PROTOCOL_ENV: &str = "ZESTBAY_PROTOCOL";
pub const DATA_ENV: &str = "ZESTBAY_EXTENSION_DATA";

fn yes() -> bool {
    true
}

fn is_true(v: &bool) -> bool {
    *v
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum MenuKind {
    #[default]
    Item,
    Check,
    Radio,
    Separator,
    Submenu,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MenuItem {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    pub kind: MenuKind,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub checked: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub group: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub items: Vec<MenuItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum NodeKind {
    Plugin,
    Subgraph,
    Virtual,
    Device,
    App,
}

impl NodeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            NodeKind::Plugin => "plugin",
            NodeKind::Subgraph => "subgraph",
            NodeKind::Virtual => "virtual",
            NodeKind::Device => "device",
            NodeKind::App => "app",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NodeMenuItem {
    pub id: String,
    pub label: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<NodeKind>,
}

impl NodeMenuItem {
    pub fn applies_to(&self, kind: NodeKind) -> bool {
        self.nodes.is_empty() || self.nodes.contains(&kind)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionDef {
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
}

pub fn event_matches(event: &str, filter: &[String]) -> bool {
    filter.is_empty()
        || filter.iter().any(|f| {
            event == f || event.strip_prefix(f.as_str()).is_some_and(|rest| rest.starts_with('-'))
        })
}

pub struct Watch {
    reader: BufReader<UnixStream>,
    early: std::collections::VecDeque<serde_json::Value>,
}

impl Watch {
    pub fn open(path: &Path, events: &[String]) -> Result<Self, CallError> {
        let mut stream = UnixStream::connect(path).map_err(CallError::NotRunning)?;
        let request = Request::Subscribe { events: events.to_vec() };
        let mut line = serde_json::to_string(&request).map_err(|e| CallError::Protocol(e.to_string()))?;
        line.push('\n');
        stream.write_all(line.as_bytes()).map_err(CallError::Io)?;
        let mut watch = Self {
            reader: BufReader::new(stream),
            early: std::collections::VecDeque::new(),
        };
        loop {
            let value = watch.next_line()?;
            if value.get("event").is_some() {
                watch.early.push_back(value);
                continue;
            }
            let reply: Response = serde_json::from_value(value).map_err(|e| CallError::Protocol(e.to_string()))?;
            if !reply.ok {
                return Err(CallError::Protocol(reply.error.unwrap_or_else(|| "ZestBay refused to send events".into())));
            }
            return Ok(watch);
        }
    }

    fn next_line(&mut self) -> Result<serde_json::Value, CallError> {
        let mut line = String::new();
        loop {
            line.clear();
            let n = self.reader.read_line(&mut line).map_err(CallError::Io)?;
            if n == 0 {
                return Err(CallError::Io(std::io::Error::new(
                    std::io::ErrorKind::UnexpectedEof,
                    "ZestBay closed the connection",
                )));
            }
            if !line.trim().is_empty() {
                return serde_json::from_str(&line).map_err(|e| CallError::Protocol(e.to_string()));
            }
        }
    }

    pub fn next_event(&mut self) -> Result<serde_json::Value, CallError> {
        if let Some(value) = self.early.pop_front() {
            return Ok(value);
        }
        loop {
            let value = self.next_line()?;
            if value.get("event").is_some() {
                return Ok(value);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menu_items_read_with_defaults() {
        let item: MenuItem = serde_json::from_str(r#"{"id":"a","label":"A"}"#).unwrap();
        assert_eq!(item.kind, MenuKind::Item);
        assert!(item.enabled);
        assert!(!item.checked);
        let text = serde_json::to_string(&item).unwrap();
        assert_eq!(text, r#"{"id":"a","label":"A","kind":"item"}"#);
        let radio: MenuItem =
            serde_json::from_str(r#"{"id":"m","label":"Music","kind":"radio","group":"chain","checked":true,"enabled":false}"#)
                .unwrap();
        assert_eq!(radio.kind, MenuKind::Radio);
        assert!(radio.checked && !radio.enabled);
        assert_eq!(radio.group, "chain");
    }

    #[test]
    fn node_menu_items_filter_by_kind() {
        let any: NodeMenuItem = serde_json::from_str(r#"{"id":"x","label":"X"}"#).unwrap();
        assert!(any.applies_to(NodeKind::App));
        let sub: NodeMenuItem = serde_json::from_str(r#"{"id":"x","label":"X","nodes":["subgraph","plugin"]}"#).unwrap();
        assert!(sub.applies_to(NodeKind::Subgraph));
        assert!(!sub.applies_to(NodeKind::Device));
    }

    #[test]
    fn event_filters_match_names_and_families() {
        assert!(event_matches("node-added", &[]));
        assert!(event_matches("node-added", &["node".into()]));
        assert!(event_matches("node-added", &["node-added".into()]));
        assert!(!event_matches("node-removed", &["node-added".into()]));
        assert!(!event_matches("nodes-x", &["node".into()]));
        assert!(!event_matches("plugin-changed", &["node".into(), "link".into()]));
    }
}
