use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};

pub mod ext;

pub use ext::{
    ActionDef, Card, CardAction, CardBadge, CardHide, CardPart, CardPartKind, CardWires, MenuItem, MenuKind, NodeKind,
    NodeMenuItem, NodeRef, Tone,
};

pub const CONFIG_DIR_ENV: &str = "ZESTBAY_CONFIG_DIR";
pub const SOCKET_ENV: &str = "ZESTBAY_SOCKET";
pub const MAX_LINE: usize = 1 << 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Switch {
    On,
    Off,
    Toggle,
}

impl Switch {
    pub fn apply(self, current: bool) -> bool {
        match self {
            Switch::On => true,
            Switch::Off => false,
            Switch::Toggle => !current,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PluginAction {
    Enable,
    Disable,
    Toggle,
    Bypass,
    Unbypass,
    Start,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WindowAction {
    Show,
    Hide,
    Toggle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum VdevKind {
    Sink,
    Source,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct VolumeOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mute: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mute_switch: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub struct TrayLook {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub letter: Option<String>,
}

impl TrayLook {
    pub fn is_empty(&self) -> bool {
        self.style.is_none() && self.color.is_none() && self.letter.is_none()
    }
}

impl VolumeOptions {
    pub fn is_empty(&self) -> bool {
        self.max.is_none() && self.mute.is_none() && self.mute_switch.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "cmd", rename_all = "kebab-case")]
pub enum Request {
    Ping,
    Status,
    Nodes,
    Node {
        node: String,
    },
    Links,
    Connect {
        output: String,
        input: String,
    },
    Disconnect {
        from: String,
        to: Option<String>,
    },
    Volume {
        node: String,
        value: Option<String>,
        hw: bool,
    },
    Mute {
        node: String,
        state: Switch,
        hw: bool,
    },
    Master {
        value: Option<String>,
    },
    MasterMute {
        state: Switch,
    },
    Tempo {
        bpm: Option<String>,
        signature: Option<String>,
        follow: Option<Switch>,
        tap: bool,
    },
    MasterTarget {
        node: Option<String>,
        clear: bool,
    },
    PluginVolume {
        plugin: String,
        param: Option<String>,
        scale: Option<String>,
        clear: bool,
        #[serde(default)]
        options: VolumeOptions,
    },
    Tray {
        node: Option<String>,
        state: Option<Switch>,
        #[serde(default)]
        look: TrayLook,
    },
    Default {
        node: Option<String>,
        clear: bool,
    },
    Plugins,
    Catalog {
        query: Option<String>,
        format: Option<String>,
    },
    Rescan,
    PluginShow {
        plugin: String,
    },
    PluginAdd {
        query: String,
        format: Option<String>,
    },
    PluginRemove {
        plugin: String,
    },
    PluginState {
        plugin: String,
        action: PluginAction,
    },
    PluginUi {
        plugin: String,
    },
    PluginLearn {
        plugin: Option<String>,
        param: Option<String>,
    },
    Params {
        plugin: String,
    },
    Param {
        plugin: String,
        param: String,
        value: Option<String>,
    },
    Presets {
        plugin: String,
    },
    PresetLoad {
        plugin: String,
        name: String,
    },
    PresetSave {
        plugin: String,
        name: String,
    },
    Rules,
    RulesSet {
        state: Switch,
    },
    Exclusive {
        state: Option<Switch>,
    },
    RulesApply,
    RulesSnapshot,
    RuleSet {
        id: String,
        state: Switch,
    },
    RuleRemove {
        id: String,
    },
    Sessions,
    SessionSwitch {
        name: String,
    },
    SessionCreate {
        name: String,
    },
    SessionRename {
        name: String,
        new_name: String,
    },
    SessionDuplicate {
        name: String,
        new_name: String,
    },
    SessionDelete {
        name: String,
    },
    Subgraphs,
    SubgraphBypass {
        subgraph: String,
        state: Switch,
    },
    SubgraphOff {
        subgraph: String,
        state: Switch,
    },
    Vdevs,
    VdevAdd {
        name: String,
        kind: VdevKind,
        channels: u32,
    },
    VdevSet {
        vdev: String,
        name: Option<String>,
        channels: Option<u32>,
    },
    VdevRemove {
        vdev: String,
    },
    Window {
        action: WindowAction,
    },
    Quit,
    Restart,
    Subscribe {
        #[serde(default)]
        events: Vec<String>,
    },
    Hello {
        extension: String,
        #[serde(default)]
        protocol: u32,
    },
    ExtensionMenu {
        #[serde(default)]
        items: Vec<MenuItem>,
        #[serde(default)]
        inline: bool,
    },
    ExtensionNodeMenu {
        #[serde(default)]
        items: Vec<NodeMenuItem>,
    },
    ExtensionActions {
        #[serde(default)]
        actions: Vec<ActionDef>,
    },
    ExtensionCards {
        #[serde(default)]
        cards: Vec<Card>,
    },
    Extensions,
    ExtensionSet {
        extension: String,
        state: Switch,
    },
    ExtensionRestart {
        extension: String,
    },
    ExtensionRun {
        extension: String,
        action: String,
    },
    ExtensionMarket {
        #[serde(default)]
        query: Option<String>,
        #[serde(default)]
        refresh: bool,
    },
    ExtensionInstall {
        extension: String,
    },
    ExtensionUninstall {
        extension: String,
    },
    Notify {
        title: String,
        #[serde(default)]
        body: String,
    },
}

impl Request {
    pub fn is_read_only(&self) -> bool {
        matches!(
            self,
            Request::Ping
                | Request::Status
                | Request::Nodes
                | Request::Node { .. }
                | Request::Links
                | Request::Plugins
                | Request::Catalog { .. }
                | Request::PluginShow { .. }
                | Request::Params { .. }
                | Request::Presets { .. }
                | Request::Rules
                | Request::Sessions
                | Request::Subgraphs
                | Request::Vdevs
                | Request::Subscribe { .. }
                | Request::Extensions
                | Request::ExtensionMarket { .. }
                | Request::Volume { value: None, .. }
                | Request::Master { value: None }
                | Request::Tempo {
                    bpm: None,
                    signature: None,
                    follow: None,
                    tap: false
                }
                | Request::MasterTarget {
                    node: None,
                    clear: false
                }
                | Request::Param { value: None, .. }
                | Request::Exclusive { state: None }
                | Request::Default {
                    node: None,
                    clear: false
                }
        ) || matches!(
            self,
            Request::PluginVolume {
                param: None,
                scale: None,
                clear: false,
                options,
                ..
            } if options.is_empty()
        ) || matches!(self, Request::Tray { state: None, look, .. } if look.is_empty())
    }

    pub fn is_extension_setup(&self) -> bool {
        matches!(
            self,
            Request::Hello { .. }
                | Request::ExtensionMenu { .. }
                | Request::ExtensionNodeMenu { .. }
                | Request::ExtensionActions { .. }
                | Request::ExtensionCards { .. }
                | Request::Notify { .. }
        )
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Response {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<serde_json::Value>,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "serde_json::Value::is_null")]
    pub data: serde_json::Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(data: serde_json::Value) -> Self {
        Self {
            id: None,
            ok: true,
            data,
            error: None,
        }
    }

    pub fn err(message: impl Into<String>) -> Self {
        Self {
            id: None,
            ok: false,
            data: serde_json::Value::Null,
            error: Some(message.into()),
        }
    }
}

pub fn parse_bpm(text: &str, current: f64) -> Result<f64, String> {
    let text = text.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic()).trim();
    let bad = || format!("\"{text}\" is not a tempo; give a BPM such as 128, or a change such as +2 or -0.5");
    let (relative, digits) = match text.as_bytes().first() {
        Some(b'+') | Some(b'-') => (true, text),
        Some(b'=') => (false, &text[1..]),
        _ => (false, text),
    };
    let value: f64 = digits.trim().parse().map_err(|_| bad())?;
    let bpm = if relative { current + value } else { value };
    if bpm.is_finite() && bpm > 0.0 { Ok(bpm) } else { Err(bad()) }
}

pub fn parse_signature(text: &str) -> Result<(u32, u32), String> {
    let bad = || format!("\"{text}\" is not a time signature; give one such as 4/4, 3/4 or 7/8");
    let (num, den) = text.trim().split_once('/').ok_or_else(bad)?;
    let num: u32 = num.trim().parse().map_err(|_| bad())?;
    let den: u32 = den.trim().parse().map_err(|_| bad())?;
    if !(1..=32).contains(&num) || ![1, 2, 4, 8, 16, 32].contains(&den) {
        return Err(bad());
    }
    Ok((num, den))
}

pub fn default_config_dir() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("~/.config"))
        .join("zestbay")
}

fn runtime_dir() -> PathBuf {
    match std::env::var_os("XDG_RUNTIME_DIR").filter(|v| !v.is_empty()) {
        Some(dir) => PathBuf::from(dir).join("zestbay"),
        None => std::env::temp_dir().join(format!("zestbay-{}", unsafe { libc::getuid() })),
    }
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        hash ^= u64::from(*b);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

pub fn socket_dir() -> PathBuf {
    runtime_dir()
}

pub fn socket_path(config_dir: Option<&Path>) -> PathBuf {
    let name = match config_dir {
        Some(dir) => {
            let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
            if dir == default_config_dir() {
                "control.sock".to_string()
            } else {
                format!(
                    "control-{:016x}.sock",
                    fnv1a(dir.as_os_str().as_encoded_bytes())
                )
            }
        }
        None => "control.sock".to_string(),
    };
    socket_dir().join(name)
}

pub fn resolve_socket(socket: Option<&Path>, config_dir: Option<&Path>) -> PathBuf {
    if let Some(path) = socket {
        return path.to_path_buf();
    }
    if let Some(path) = std::env::var_os(SOCKET_ENV).filter(|v| !v.is_empty()) {
        return PathBuf::from(path);
    }
    socket_path(config_dir)
}

#[derive(Debug)]
pub enum CallError {
    NotRunning(std::io::Error),
    Io(std::io::Error),
    Protocol(String),
}

impl std::fmt::Display for CallError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CallError::NotRunning(e) => write!(f, "ZestBay is not running ({e})"),
            CallError::Io(e) => write!(f, "lost the connection to ZestBay: {e}"),
            CallError::Protocol(e) => write!(f, "unexpected reply from ZestBay: {e}"),
        }
    }
}

impl std::error::Error for CallError {}

pub fn call(path: &Path, request: &Request, timeout: Duration) -> Result<Response, CallError> {
    let mut stream = UnixStream::connect(path).map_err(CallError::NotRunning)?;
    stream.set_read_timeout(Some(timeout)).map_err(CallError::Io)?;
    stream.set_write_timeout(Some(timeout)).map_err(CallError::Io)?;
    let mut line = serde_json::to_string(request).map_err(|e| CallError::Protocol(e.to_string()))?;
    line.push('\n');
    stream.write_all(line.as_bytes()).map_err(CallError::Io)?;
    let mut reader = BufReader::new(stream).take(MAX_LINE as u64);
    let mut reply = String::new();
    reader.read_line(&mut reply).map_err(CallError::Io)?;
    if reply.trim().is_empty() {
        return Err(CallError::Protocol("empty reply".into()));
    }
    serde_json::from_str(&reply).map_err(|e| CallError::Protocol(e.to_string()))
}

pub fn is_running(path: &Path) -> bool {
    matches!(
        call(path, &Request::Ping, Duration::from_secs(2)),
        Ok(Response { ok: true, .. })
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip_as_tagged_json() {
        let req = Request::Param {
            plugin: "eq".into(),
            param: "gain".into(),
            value: Some("+3".into()),
        };
        let text = serde_json::to_string(&req).unwrap();
        assert!(text.contains("\"cmd\":\"param\""));
        assert_eq!(serde_json::from_str::<Request>(&text).unwrap(), req);
        let mute: Request = serde_json::from_str(r#"{"cmd":"mute","node":"Speakers","state":"toggle","hw":false}"#).unwrap();
        assert_eq!(
            mute,
            Request::Mute {
                node: "Speakers".into(),
                state: Switch::Toggle,
                hw: false
            }
        );
    }

    #[test]
    fn extension_requests_read_with_defaults() {
        let hello: Request = serde_json::from_str(r#"{"cmd":"hello","extension":"chains"}"#).unwrap();
        assert_eq!(hello, Request::Hello { extension: "chains".into(), protocol: 0 });
        let sub: Request = serde_json::from_str(r#"{"cmd":"subscribe"}"#).unwrap();
        assert_eq!(sub, Request::Subscribe { events: Vec::new() });
        let menu: Request = serde_json::from_str(
            r#"{"cmd":"extension-menu","items":[{"id":"a","label":"A","kind":"check","checked":true}]}"#,
        )
        .unwrap();
        let Request::ExtensionMenu { items, inline } = menu else { panic!("not a menu") };
        assert!(!inline);
        assert_eq!(items[0].kind, MenuKind::Check);
        assert!(items[0].checked);
    }

    #[test]
    fn socket_names_depend_on_the_config_dir() {
        let default = socket_path(None);
        assert!(default.ends_with("control.sock"));
        assert_eq!(socket_path(Some(&default_config_dir())), default);
        let other = socket_path(Some(Path::new("/tmp/zestbay-test-config")));
        assert_ne!(other, default);
        assert_eq!(other, socket_path(Some(Path::new("/tmp/zestbay-test-config"))));
    }

    #[test]
    fn switch_applies_to_state() {
        assert!(Switch::On.apply(false));
        assert!(!Switch::Off.apply(true));
        assert!(Switch::Toggle.apply(false));
        assert!(!Switch::Toggle.apply(true));
    }

    #[test]
    fn reads_and_writes_are_classified() {
        assert!(Request::Status.is_read_only());
        assert!(
            Request::Volume {
                node: "x".into(),
                value: None,
                hw: false
            }
            .is_read_only()
        );
        assert!(
            !Request::Volume {
                node: "x".into(),
                value: Some("50%".into()),
                hw: false
            }
            .is_read_only()
        );
        assert!(!Request::Quit.is_read_only());
        assert!(Request::Subscribe { events: Vec::new() }.is_read_only());
        assert!(Request::Extensions.is_read_only());
        assert!(!Request::ExtensionRun { extension: "x".into(), action: "y".into() }.is_read_only());
        assert!(Request::ExtensionMenu { items: Vec::new(), inline: false }.is_extension_setup());
        assert!(!Request::Status.is_extension_setup());
        assert!(Request::Master { value: None }.is_read_only());
        assert!(Request::Tempo { bpm: None, signature: None, follow: None, tap: false }.is_read_only());
        assert!(!Request::Tempo { bpm: Some("120".into()), signature: None, follow: None, tap: false }.is_read_only());
        assert!(!Request::Tempo { bpm: None, signature: None, follow: None, tap: true }.is_read_only());
        assert!(!Request::Master { value: Some("+5%".into()) }.is_read_only());
        assert!(!Request::MasterMute { state: Switch::Toggle }.is_read_only());
        assert!(Request::MasterTarget { node: None, clear: false }.is_read_only());
        assert!(!Request::MasterTarget { node: None, clear: true }.is_read_only());
        assert!(
            Request::PluginVolume { plugin: "x".into(), param: None, scale: None, clear: false, options: VolumeOptions::default() }
                .is_read_only()
        );
        assert!(
            !Request::PluginVolume {
                plugin: "x".into(),
                param: None,
                scale: Some("db".into()),
                clear: false,
                options: VolumeOptions::default()
            }
            .is_read_only()
        );
        assert!(
            !Request::PluginVolume {
                plugin: "x".into(),
                param: None,
                scale: None,
                clear: false,
                options: VolumeOptions { max: Some("-12".into()), ..Default::default() }
            }
            .is_read_only()
        );
        assert!(Request::Tray { node: None, state: None, look: TrayLook::default() }.is_read_only());
        assert!(!Request::Tray { node: Some("x".into()), state: Some(Switch::On), look: TrayLook::default() }.is_read_only());
        let look = TrayLook { style: Some("mic".into()), ..TrayLook::default() };
        assert!(!Request::Tray { node: Some("x".into()), state: None, look }.is_read_only());
    }

    #[test]
    fn tempo_values_parse() {
        assert_eq!(parse_bpm("128", 120.0), Ok(128.0));
        assert_eq!(parse_bpm("97.5 bpm", 120.0), Ok(97.5));
        assert_eq!(parse_bpm("+2", 120.0), Ok(122.0));
        assert_eq!(parse_bpm("-0.5", 120.0), Ok(119.5));
        assert_eq!(parse_bpm("=90", 120.0), Ok(90.0));
        assert!(parse_bpm("fast", 120.0).is_err());
        assert!(parse_bpm("-200", 120.0).is_err());
        assert_eq!(parse_signature("7/8"), Ok((7, 8)));
        assert_eq!(parse_signature(" 3 / 4 "), Ok((3, 4)));
        assert!(parse_signature("4").is_err());
        assert!(parse_signature("4/3").is_err());
        assert!(parse_signature("0/4").is_err());
    }
}
