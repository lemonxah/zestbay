mod queue;

use queue::RequestQueue;

use std::io::ErrorKind;
use std::net::{SocketAddr, UdpSocket};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use rosc::{OscMessage, OscPacket, OscType};

pub const DEFAULT_PORT: u16 = 9000;

const ROOT: &str = "zestbay";

#[derive(Debug, Clone, PartialEq)]
pub enum OscAction {
    Enable {
        plugin: String,
        enabled: bool,
    },
    Bypass {
        plugin: String,
        bypassed: bool,
    },
    Toggle {
        plugin: String,
    },
    SubgraphBypass {
        subgraph: String,
        bypassed: bool,
    },
    SubgraphEnable {
        subgraph: String,
        enabled: bool,
    },
    ExtensionAction {
        extension: String,
        action: String,
    },
    Param {
        plugin: String,
        param: String,
        value: f32,
        normalized: bool,
    },
    Preset {
        plugin: String,
        name: String,
    },
    ListPlugins,
    ListParams {
        plugin: String,
    },
    ListSessions,
    LoadSession {
        name: String,
    },
    ListNodes,
    NodeVolume {
        node: String,
        value: Option<f32>,
    },
    NodeMute {
        node: String,
        muted: Option<bool>,
    },
    MasterVolume {
        value: Option<f32>,
    },
    MasterStep {
        steps: i32,
    },
    MasterMute {
        muted: Option<bool>,
    },
    Tempo {
        bpm: Option<f32>,
    },
    TempoTap,
}

fn press(args: &[OscType]) -> bool {
    args.first().and_then(number).is_none_or(|v| v > 0.5)
}

fn whole_steps(v: f32) -> i32 {
    let r = v.round() as i32;
    if r == 0 && v != 0.0 { v.signum() as i32 } else { r }
}

#[derive(Debug, Clone)]
pub struct OscRequest {
    pub action: OscAction,
    pub from: SocketAddr,
}

pub fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

fn number(arg: &OscType) -> Option<f32> {
    match arg {
        OscType::Float(v) => Some(*v),
        OscType::Double(v) => Some(*v as f32),
        OscType::Int(v) => Some(*v as f32),
        OscType::Long(v) => Some(*v as f32),
        OscType::Bool(v) => Some(if *v { 1.0 } else { 0.0 }),
        _ => None,
    }
    .filter(|v| v.is_finite())
}

fn string(arg: &OscType) -> Option<String> {
    match arg {
        OscType::String(s) => Some(s.clone()),
        _ => None,
    }
}

pub fn parse(addr: &str, args: &[OscType]) -> Result<OscAction, String> {
    let parts: Vec<&str> = addr.split('/').skip(1).collect();
    match parts.as_slice() {
        [r, "plugins"] if *r == ROOT => Ok(OscAction::ListPlugins),
        [r, "nodes"] if *r == ROOT => Ok(OscAction::ListNodes),
        [r, "node", node, "volume"] if *r == ROOT && !node.is_empty() => Ok(OscAction::NodeVolume {
            node: node.to_string(),
            value: args.first().and_then(number),
        }),
        [r, "node", node, "mute"] if *r == ROOT && !node.is_empty() => Ok(OscAction::NodeMute {
            node: node.to_string(),
            muted: args.first().and_then(number).map(|v| v > 0.5),
        }),
        [r, "master", "volume"] if *r == ROOT => Ok(OscAction::MasterVolume {
            value: args.first().and_then(number),
        }),
        [r, "master", "mute"] if *r == ROOT => Ok(OscAction::MasterMute {
            muted: args.first().and_then(number).map(|v| v > 0.5),
        }),
        [r, "master", "step"] if *r == ROOT => match args.first().and_then(number).map(whole_steps) {
            Some(0) => Err("step 0 does nothing".into()),
            Some(steps) => Ok(OscAction::MasterStep { steps }),
            None => Err("master/step needs a number argument".into()),
        },
        [r, "master", dir @ ("up" | "down")] if *r == ROOT => {
            if press(args) {
                Ok(OscAction::MasterStep {
                    steps: if *dir == "up" { 1 } else { -1 },
                })
            } else {
                Err("button release ignored".into())
            }
        }
        [r, "tempo"] if *r == ROOT => Ok(OscAction::Tempo {
            bpm: args.first().and_then(number),
        }),
        [r, "tempo", "tap"] if *r == ROOT => {
            if press(args) {
                Ok(OscAction::TempoTap)
            } else {
                Err("button release ignored".into())
            }
        }
        [r, "subgraph", subgraph, "bypass"] if *r == ROOT && !subgraph.is_empty() => Ok(OscAction::SubgraphBypass {
            subgraph: subgraph.to_string(),
            bypassed: args.first().and_then(number).is_none_or(|v| v > 0.5),
        }),
        [r, "subgraph", subgraph, "enable"] if *r == ROOT && !subgraph.is_empty() => Ok(OscAction::SubgraphEnable {
            subgraph: subgraph.to_string(),
            enabled: args.first().and_then(number).is_none_or(|v| v > 0.5),
        }),
        [r, "ext", extension, action] if *r == ROOT && !extension.is_empty() && !action.is_empty() => {
            match args.first().and_then(number) {
                Some(v) if v <= 0.5 => Err("action release ignored".into()),
                _ => Ok(OscAction::ExtensionAction { extension: extension.to_string(), action: action.to_string() }),
            }
        }
        [r, "sessions"] if *r == ROOT => Ok(OscAction::ListSessions),
        [r, "session", "load"] if *r == ROOT => args
            .first()
            .and_then(string)
            .map(|name| OscAction::LoadSession { name })
            .ok_or_else(|| "session/load needs a name argument".to_string()),
        [r, "plugin", plugin, rest @ ..] if *r == ROOT && !plugin.is_empty() => {
            let plugin = plugin.to_string();
            match rest {
                ["enable"] => {
                    let on = args.first().and_then(number).is_none_or(|v| v > 0.5);
                    Ok(OscAction::Enable {
                        plugin,
                        enabled: on,
                    })
                }
                ["bypass"] => {
                    let on = args.first().and_then(number).is_none_or(|v| v > 0.5);
                    Ok(OscAction::Bypass {
                        plugin,
                        bypassed: on,
                    })
                }
                ["toggle"] => match args.first().and_then(number) {
                    Some(v) if v <= 0.5 => Err("toggle release ignored".into()),
                    _ => Ok(OscAction::Toggle { plugin }),
                },
                ["preset"] => args
                    .first()
                    .and_then(string)
                    .map(|name| OscAction::Preset { plugin, name })
                    .ok_or_else(|| "preset needs a name argument".to_string()),
                ["params"] => Ok(OscAction::ListParams { plugin }),
                ["param", param] | ["param", param, "normalized"] if !param.is_empty() => {
                    let normalized = rest.len() == 3;
                    let value = args
                        .first()
                        .and_then(number)
                        .ok_or_else(|| "parameter needs a number argument".to_string())?;
                    Ok(OscAction::Param {
                        plugin,
                        param: param.to_string(),
                        value,
                        normalized,
                    })
                }
                _ => Err(format!("unknown address {addr}")),
            }
        }
        _ => Err(format!("unknown address {addr}")),
    }
}

fn flatten(packet: OscPacket, out: &mut Vec<OscMessage>) {
    match packet {
        OscPacket::Message(m) => out.push(m),
        OscPacket::Bundle(b) => b.content.into_iter().for_each(|p| flatten(p, out)),
    }
}

pub struct OscServer {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    queue: Arc<RequestQueue>,
    socket: UdpSocket,
}

impl OscServer {
    pub fn start(listen_all: bool, port: u16) -> std::io::Result<Self> {
        let host = if listen_all { "0.0.0.0" } else { "127.0.0.1" };
        let socket = UdpSocket::bind((host, port))?;
        socket.set_read_timeout(Some(Duration::from_millis(200)))?;
        let reader = socket.try_clone()?;
        let stop = Arc::new(AtomicBool::new(false));
        let queue = Arc::new(RequestQueue::default());
        let thread = {
            let stop = stop.clone();
            let queue = queue.clone();
            std::thread::Builder::new()
                .name("osc".into())
                .spawn(move || serve(reader, queue, stop))?
        };
        log::info!("OSC listening on {host}:{port}");
        Ok(Self {
            stop,
            thread: Some(thread),
            queue,
            socket,
        })
    }

    pub fn drain(&self) -> Vec<OscRequest> {
        self.queue.drain()
    }

    pub fn reply(&self, to: SocketAddr, addr: &str, args: Vec<OscType>) {
        let packet = OscPacket::Message(OscMessage {
            addr: addr.to_string(),
            args,
        });
        if let Ok(bytes) = rosc::encoder::encode(&packet) {
            let _ = self.socket.send_to(&bytes, to);
        }
    }
}

impl Drop for OscServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Ok(addr) = self.socket.local_addr() {
            let _ = self.socket.send_to(&[], ("127.0.0.1", addr.port()));
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

fn serve(socket: UdpSocket, queue: Arc<RequestQueue>, stop: Arc<AtomicBool>) {
    let mut buf = vec![0u8; 65536];
    while !stop.load(Ordering::Relaxed) {
        let (n, from) = match socket.recv_from(&mut buf) {
            Ok(r) => r,
            Err(e) if matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut) => continue,
            Err(e) => {
                log::warn!("OSC receive failed: {e}");
                std::thread::sleep(Duration::from_millis(200));
                continue;
            }
        };
        let packet = match rosc::decoder::decode_udp(&buf[..n]) {
            Ok((_, packet)) => packet,
            Err(e) => {
                log::debug!("OSC: undecodable packet from {from}: {e:?}");
                continue;
            }
        };
        let mut messages = Vec::new();
        flatten(packet, &mut messages);
        for m in messages {
            match parse(&m.addr, &m.args) {
                Ok(action) => {
                    queue.push(OscRequest { action, from });
                    crate::wake::request();
                }
                Err(why) => log::debug!("OSC: ignored {} from {from}: {why}", m.addr),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(v: f32) -> Vec<OscType> {
        vec![OscType::Float(v)]
    }

    #[test]
    fn slug_folds_names() {
        assert_eq!(slug("Reverb 1"), "reverb_1");
        assert_eq!(
            slug("  LSP -- Compressor (stereo) "),
            "lsp_compressor_stereo"
        );
        assert_eq!(slug("reverb_1"), "reverb_1");
    }

    #[test]
    fn enable_and_bypass() {
        assert_eq!(
            parse("/zestbay/plugin/reverb/enable", &f(1.0)),
            Ok(OscAction::Enable {
                plugin: "reverb".into(),
                enabled: true
            })
        );
        assert_eq!(
            parse("/zestbay/plugin/reverb/enable", &[OscType::Int(0)]),
            Ok(OscAction::Enable {
                plugin: "reverb".into(),
                enabled: false
            })
        );
        assert_eq!(
            parse("/zestbay/plugin/reverb/bypass", &[OscType::Bool(true)]),
            Ok(OscAction::Bypass {
                plugin: "reverb".into(),
                bypassed: true
            })
        );
        assert_eq!(
            parse("/zestbay/plugin/reverb/enable", &[]),
            Ok(OscAction::Enable {
                plugin: "reverb".into(),
                enabled: true
            })
        );
    }

    #[test]
    fn subgraph_bypass() {
        assert_eq!(
            parse("/zestbay/subgraph/listen/bypass", &[]),
            Ok(OscAction::SubgraphBypass {
                subgraph: "listen".into(),
                bypassed: true
            })
        );
        assert_eq!(
            parse("/zestbay/subgraph/listen/bypass", &[OscType::Int(0)]),
            Ok(OscAction::SubgraphBypass {
                subgraph: "listen".into(),
                bypassed: false
            })
        );
        assert!(parse("/zestbay/subgraph//bypass", &[]).is_err());
    }

    #[test]
    fn subgraph_enable() {
        assert_eq!(
            parse("/zestbay/subgraph/listen/enable", &[OscType::Int(0)]),
            Ok(OscAction::SubgraphEnable {
                subgraph: "listen".into(),
                enabled: false
            })
        );
        assert_eq!(
            parse("/zestbay/subgraph/listen/enable", &[]),
            Ok(OscAction::SubgraphEnable {
                subgraph: "listen".into(),
                enabled: true
            })
        );
        assert!(parse("/zestbay/subgraph//enable", &[]).is_err());
    }

    #[test]
    fn extension_actions_run_on_press() {
        assert_eq!(
            parse("/zestbay/ext/chains/next", &[]),
            Ok(OscAction::ExtensionAction { extension: "chains".into(), action: "next".into() })
        );
        assert_eq!(
            parse("/zestbay/ext/chains/next", &f(1.0)),
            Ok(OscAction::ExtensionAction { extension: "chains".into(), action: "next".into() })
        );
        assert!(parse("/zestbay/ext/chains/next", &f(0.0)).is_err());
        assert!(parse("/zestbay/ext//next", &[]).is_err());
    }

    #[test]
    fn toggle_acts_on_press_only() {
        assert_eq!(
            parse("/zestbay/plugin/eq/toggle", &f(1.0)),
            Ok(OscAction::Toggle {
                plugin: "eq".into()
            })
        );
        assert_eq!(
            parse("/zestbay/plugin/eq/toggle", &[]),
            Ok(OscAction::Toggle {
                plugin: "eq".into()
            })
        );
        assert!(parse("/zestbay/plugin/eq/toggle", &f(0.0)).is_err());
    }

    #[test]
    fn parameters() {
        assert_eq!(
            parse("/zestbay/plugin/comp/param/threshold", &[OscType::Int(-12)]),
            Ok(OscAction::Param {
                plugin: "comp".into(),
                param: "threshold".into(),
                value: -12.0,
                normalized: false
            })
        );
        assert_eq!(
            parse("/zestbay/plugin/comp/param/threshold/normalized", &f(0.5)),
            Ok(OscAction::Param {
                plugin: "comp".into(),
                param: "threshold".into(),
                value: 0.5,
                normalized: true
            })
        );
        assert!(parse("/zestbay/plugin/comp/param/threshold", &[]).is_err());
        assert!(parse("/zestbay/plugin/comp/param/threshold", &f(f32::NAN)).is_err());
    }

    #[test]
    fn presets_and_queries() {
        assert_eq!(
            parse(
                "/zestbay/plugin/comp/preset",
                &[OscType::String("Vocal".into())]
            ),
            Ok(OscAction::Preset {
                plugin: "comp".into(),
                name: "Vocal".into()
            })
        );
        assert!(parse("/zestbay/plugin/comp/preset", &f(1.0)).is_err());
        assert_eq!(parse("/zestbay/plugins", &[]), Ok(OscAction::ListPlugins));
        assert_eq!(
            parse("/zestbay/plugin/comp/params", &[]),
            Ok(OscAction::ListParams {
                plugin: "comp".into()
            })
        );
    }

    #[test]
    fn sessions() {
        assert_eq!(parse("/zestbay/sessions", &[]), Ok(OscAction::ListSessions));
        assert_eq!(
            parse("/zestbay/session/load", &[OscType::String("live".into())]),
            Ok(OscAction::LoadSession {
                name: "live".into()
            })
        );
        assert!(parse("/zestbay/session/load", &[]).is_err());
        assert!(parse("/zestbay/session/load", &f(1.0)).is_err());
    }

    #[test]
    fn links_and_unknown_addresses_are_not_controllable() {
        assert!(parse("/zestbay/link/connect", &[]).is_err());
        assert!(parse("/zestbay/plugin/comp/nonsense", &[]).is_err());
        assert!(parse("/other/plugins", &[]).is_err());
        assert!(parse("/zestbay/plugin//enable", &f(1.0)).is_err());
    }

    #[test]
    fn volume_addresses() {
        assert_eq!(parse("/zestbay/nodes", &[]), Ok(OscAction::ListNodes));
        assert_eq!(
            parse("/zestbay/node/media_sink/volume", &f(0.4)),
            Ok(OscAction::NodeVolume { node: "media_sink".into(), value: Some(0.4) })
        );
        assert_eq!(
            parse("/zestbay/node/firefox/volume", &[]),
            Ok(OscAction::NodeVolume { node: "firefox".into(), value: None })
        );
        assert_eq!(
            parse("/zestbay/node/firefox/mute", &[OscType::Int(1)]),
            Ok(OscAction::NodeMute { node: "firefox".into(), muted: Some(true) })
        );
        assert_eq!(
            parse("/zestbay/node/firefox/mute", &[]),
            Ok(OscAction::NodeMute { node: "firefox".into(), muted: None })
        );
        assert!(parse("/zestbay/node//volume", &f(0.5)).is_err());
        assert_eq!(parse("/zestbay/master/volume", &f(0.7)), Ok(OscAction::MasterVolume { value: Some(0.7) }));
        assert_eq!(parse("/zestbay/master/volume", &[]), Ok(OscAction::MasterVolume { value: None }));
        assert_eq!(parse("/zestbay/master/mute", &f(0.0)), Ok(OscAction::MasterMute { muted: Some(false) }));
        assert_eq!(parse("/zestbay/master/mute", &[]), Ok(OscAction::MasterMute { muted: None }));
        assert_eq!(parse("/zestbay/master/step", &f(-2.0)), Ok(OscAction::MasterStep { steps: -2 }));
        assert_eq!(parse("/zestbay/master/step", &f(0.3)), Ok(OscAction::MasterStep { steps: 1 }));
        assert!(parse("/zestbay/master/step", &f(0.0)).is_err());
        assert!(parse("/zestbay/master/step", &[]).is_err());
        assert_eq!(parse("/zestbay/master/up", &f(1.0)), Ok(OscAction::MasterStep { steps: 1 }));
        assert_eq!(parse("/zestbay/master/down", &[]), Ok(OscAction::MasterStep { steps: -1 }));
        assert_eq!(parse("/zestbay/tempo", &f(128.0)), Ok(OscAction::Tempo { bpm: Some(128.0) }));
        assert_eq!(parse("/zestbay/tempo", &[]), Ok(OscAction::Tempo { bpm: None }));
        assert_eq!(parse("/zestbay/tempo/tap", &[]), Ok(OscAction::TempoTap));
        assert_eq!(parse("/zestbay/tempo/tap", &f(1.0)), Ok(OscAction::TempoTap));
        assert!(parse("/zestbay/tempo/tap", &f(0.0)).is_err());
        assert!(parse("/zestbay/master/up", &f(0.0)).is_err());
        assert!(parse("/zestbay/master/sideways", &[]).is_err());
    }

    #[test]
    fn stopping_does_not_wait_for_the_next_packet() {
        let began = std::time::Instant::now();
        for listen_all in [false, true, false, true, false, true] {
            drop(OscServer::start(listen_all, 0).expect("bind"));
        }
        assert!(began.elapsed() < Duration::from_millis(600), "{:?}", began.elapsed());
    }

    #[test]
    fn server_receives_and_coalesces() {
        let server = OscServer::start(false, 0).expect("bind");
        let port = server.socket.local_addr().unwrap().port();
        let client = UdpSocket::bind("127.0.0.1:0").unwrap();
        let send = |addr: &str, args: Vec<OscType>| {
            let bytes = rosc::encoder::encode(&OscPacket::Message(OscMessage {
                addr: addr.into(),
                args,
            }))
            .unwrap();
            client.send_to(&bytes, ("127.0.0.1", port)).unwrap();
        };
        send("/zestbay/plugin/a/param/gain", f(1.0));
        send("/zestbay/plugin/a/param/gain", f(2.0));
        send("/zestbay/plugin/a/enable", f(0.0));
        std::thread::sleep(Duration::from_millis(400));
        let got = server.drain();
        assert_eq!(got.len(), 2, "{got:?}");
        assert!(matches!(&got[0].action, OscAction::Param { value, .. } if *value == 2.0));
        assert!(matches!(
            &got[1].action,
            OscAction::Enable { enabled: false, .. }
        ));
    }
}
