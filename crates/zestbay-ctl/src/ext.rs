use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{CallError, Request, Response};

pub const PROTOCOL: u32 = 2;
pub const FEATURES: &[&str] = &["request-id", "notify", "menu", "node-menu", "actions", "cards", "events", "market"];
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

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub enum Tone {
    #[default]
    Neutral,
    Accent,
    Good,
    Warning,
    Danger,
    Muted,
    Custom([u8; 3]),
}

impl TryFrom<String> for Tone {
    type Error = String;

    fn try_from(text: String) -> Result<Self, String> {
        let custom = || {
            let hex = text.strip_prefix('#').filter(|h| h.len() == 6 && h.bytes().all(|b| b.is_ascii_hexdigit()))?;
            let [_, r, g, b] = u32::from_str_radix(hex, 16).ok()?.to_be_bytes();
            Some(Tone::Custom([r, g, b]))
        };
        Ok(match text.as_str() {
            "neutral" => Tone::Neutral,
            "accent" => Tone::Accent,
            "good" => Tone::Good,
            "warning" => Tone::Warning,
            "danger" => Tone::Danger,
            "muted" => Tone::Muted,
            _ => custom().ok_or_else(|| {
                format!("unknown tone \"{text}\": use neutral, accent, good, warning, danger, muted or #rrggbb")
            })?,
        })
    }
}

impl From<Tone> for String {
    fn from(tone: Tone) -> String {
        match tone {
            Tone::Neutral => "neutral".into(),
            Tone::Accent => "accent".into(),
            Tone::Good => "good".into(),
            Tone::Warning => "warning".into(),
            Tone::Danger => "danger".into(),
            Tone::Muted => "muted".into(),
            Tone::Custom([r, g, b]) => format!("#{r:02x}{g:02x}{b:02x}"),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardPartKind {
    #[default]
    Button,
    Text,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardAction {
    Open,
    Bypass,
    Power,
    Ui,
    Params,
}

impl CardAction {
    pub fn works_on(self, kind: NodeKind) -> bool {
        match self {
            CardAction::Open => kind == NodeKind::Subgraph,
            CardAction::Bypass | CardAction::Power => matches!(kind, NodeKind::Subgraph | NodeKind::Plugin),
            CardAction::Ui | CardAction::Params => kind == NodeKind::Plugin,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardPart {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub id: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub label: String,
    #[serde(default)]
    pub kind: CardPartKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tip: String,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enabled: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mono: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action: Option<CardAction>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardBadge {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub plain: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardHide {
    Pin,
    Tags,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CardWires {
    Dashed,
    Faint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum NodeRef {
    Id(u32),
    Name(String),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Card {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subgraph: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeRef>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<NodeKind>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub badge: Option<CardBadge>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<Tone>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub dim: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub width: Option<u32>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub outputs: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_wires: Option<CardWires>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub output_wires: Option<CardWires>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub header: Vec<CardPart>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub center: Vec<CardPart>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<Vec<CardPart>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub footer: Option<Vec<CardPart>>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub click: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub hide: Vec<CardHide>,
}

impl Card {
    pub fn hides(&self, what: CardHide) -> bool {
        self.hide.contains(&what)
    }

    pub fn parts(&self) -> impl Iterator<Item = &CardPart> {
        let footer = self.footer.iter().flatten();
        self.header.iter().chain(&self.center).chain(self.rows.iter().flatten()).chain(footer)
    }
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
    fn cards_read_with_defaults_and_write_back_the_same() {
        let text = r##"{"subgraph":"sg-1","badge":{"text":"SG"},"tone":"#10ff80","width":336,"inputs":["IN (1ch)"],"input_wires":"dashed","output_wires":"faint","header":[{"id":"on","label":"ON","kind":"button","tone":"accent"}],"footer":[{"label":"Open","kind":"button","action":"open"}],"hide":["pin","tags"]}"##;
        let card: Card = serde_json::from_str(text).unwrap();
        assert_eq!(card.tone, Some(Tone::Custom([0x10, 0xff, 0x80])));
        assert!(card.header[0].enabled && card.hides(CardHide::Tags) && !card.dim);
        assert_eq!(card.parts().count(), 2);
        assert_eq!(serde_json::to_string(&card).unwrap(), text);
        let by_id: Card = serde_json::from_str(r#"{"node":42,"footer":[]}"#).unwrap();
        assert_eq!((by_id.node, by_id.footer), (Some(NodeRef::Id(42)), Some(Vec::new())));
        let by_name: Card = serde_json::from_str(r#"{"node":"Sink:Speakers"}"#).unwrap();
        assert_eq!((by_name.node, by_name.footer), (Some(NodeRef::Name("Sink:Speakers".into())), None));
        for bad in [r#"{"tone":"pink"}"#, r##"{"tone":"#12345"}"##, r##"{"tone":"#+12345"}"##, r#"{"hide":["all"]}"#] {
            assert!(serde_json::from_str::<Card>(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn card_actions_only_work_where_they_mean_something() {
        assert!(CardAction::Open.works_on(NodeKind::Subgraph) && !CardAction::Open.works_on(NodeKind::Plugin));
        assert!(CardAction::Params.works_on(NodeKind::Plugin) && !CardAction::Params.works_on(NodeKind::Device));
        assert!(CardAction::Bypass.works_on(NodeKind::Subgraph) && !CardAction::Bypass.works_on(NodeKind::App));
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
