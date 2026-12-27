use std::net::{SocketAddr, ToSocketAddrs, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rosc::{OscMessage, OscPacket, OscType};

pub const ENV: &str = "NSM_URL";
pub const APP_NAME: &str = "ZestBay";
pub const CAPABILITIES: &str = ":optional-gui:";
pub const API_MAJOR: i32 = 1;
pub const API_MINOR: i32 = 1;
pub const ERR_GENERAL: i32 = -1;
pub const ERR_NOT_NOW: i32 = -8;
pub const ERR_CREATE_FAILED: i32 = -10;
const GUI_FILE: &str = "nsm.json";
const OPEN_TIMEOUT: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    AnnounceReply { server: String, capabilities: String },
    AnnounceError { code: i32, message: String },
    Open { path: String, display_name: String, client_id: String },
    Save,
    ShowGui,
    HideGui,
    SessionLoaded,
}

pub fn server_address(url: &str) -> Option<String> {
    let rest = url.trim().strip_prefix("osc.udp://")?;
    let host_port = rest.trim_end_matches('/');
    let (host, port) = host_port.rsplit_once(':')?;
    if host.is_empty() || port.parse::<u16>().is_err() {
        return None;
    }
    Some(host_port.to_string())
}

fn resolve(address: &str) -> Option<SocketAddr> {
    prefer_ipv4(address.to_socket_addrs().ok()?.collect())
}

fn prefer_ipv4(found: Vec<SocketAddr>) -> Option<SocketAddr> {
    found.iter().find(|a| a.is_ipv4()).or(found.first()).copied()
}

fn text(arg: Option<&OscType>) -> Option<String> {
    match arg? {
        OscType::String(s) => Some(s.clone()),
        _ => None,
    }
}

fn int(arg: Option<&OscType>) -> Option<i32> {
    match arg? {
        OscType::Int(i) => Some(*i),
        _ => None,
    }
}

pub fn parse(msg: &OscMessage) -> Option<Event> {
    let a = &msg.args;
    match msg.addr.as_str() {
        "/reply" if text(a.first()).as_deref() == Some("/nsm/server/announce") => Some(Event::AnnounceReply {
            server: text(a.get(2)).unwrap_or_default(),
            capabilities: text(a.get(3)).unwrap_or_default(),
        }),
        "/error" if text(a.first()).as_deref() == Some("/nsm/server/announce") => Some(Event::AnnounceError {
            code: int(a.get(1)).unwrap_or(ERR_GENERAL),
            message: text(a.get(2)).unwrap_or_default(),
        }),
        "/nsm/client/open" => Some(Event::Open {
            path: text(a.first())?,
            display_name: text(a.get(1)).unwrap_or_default(),
            client_id: text(a.get(2)).unwrap_or_default(),
        }),
        "/nsm/client/save" => Some(Event::Save),
        "/nsm/client/show_optional_gui" => Some(Event::ShowGui),
        "/nsm/client/hide_optional_gui" => Some(Event::HideGui),
        "/nsm/client/session_is_loaded" => Some(Event::SessionLoaded),
        _ => None,
    }
}

fn message(addr: &str, args: Vec<OscType>) -> OscMessage {
    OscMessage {
        addr: addr.to_string(),
        args,
    }
}

pub fn announce_message(executable: &str, pid: u32) -> OscMessage {
    message(
        "/nsm/server/announce",
        vec![
            OscType::String(APP_NAME.into()),
            OscType::String(CAPABILITIES.into()),
            OscType::String(executable.into()),
            OscType::Int(API_MAJOR),
            OscType::Int(API_MINOR),
            OscType::Int(pid as i32),
        ],
    )
}

pub fn reply_message(to: &str, text: &str) -> OscMessage {
    message("/reply", vec![OscType::String(to.into()), OscType::String(text.into())])
}

pub fn error_message(to: &str, code: i32, text: &str) -> OscMessage {
    message(
        "/error",
        vec![OscType::String(to.into()), OscType::Int(code), OscType::String(text.into())],
    )
}

pub fn gui_message(shown: bool) -> OscMessage {
    message(
        if shown { "/nsm/client/gui_is_shown" } else { "/nsm/client/gui_is_hidden" },
        Vec::new(),
    )
}

fn flatten(packet: OscPacket, out: &mut Vec<OscMessage>) {
    match packet {
        OscPacket::Message(m) => out.push(m),
        OscPacket::Bundle(b) => b.content.into_iter().for_each(|p| flatten(p, out)),
    }
}

fn decode(bytes: &[u8]) -> Vec<OscMessage> {
    let mut out = Vec::new();
    if let Ok((_, packet)) = rosc::decoder::decode_udp(bytes) {
        flatten(packet, &mut out);
    }
    out
}

pub struct Nsm {
    socket: UdpSocket,
    server: SocketAddr,
    events: Arc<Mutex<Vec<Event>>>,
    gui_reported: Mutex<Option<bool>>,
    pub path: PathBuf,
    pub client_id: String,
    pub server_name: String,
}

static NSM: OnceLock<Nsm> = OnceLock::new();

pub fn get() -> Option<&'static Nsm> {
    NSM.get()
}

pub fn active() -> bool {
    NSM.get().is_some()
}

impl Nsm {
    fn send(&self, msg: OscMessage) {
        match rosc::encoder::encode(&OscPacket::Message(msg)) {
            Ok(bytes) => {
                if let Err(e) = self.socket.send_to(&bytes, self.server) {
                    log::warn!("NSM: could not reach the session manager: {e}");
                }
            }
            Err(e) => log::warn!("NSM: could not encode a message: {e}"),
        }
    }

    pub fn reply(&self, to: &str, text: &str) {
        self.send(reply_message(to, text));
    }

    pub fn error(&self, to: &str, code: i32, text: &str) {
        self.send(error_message(to, code, text));
    }

    pub fn report_gui(&self, shown: bool) {
        let mut last = self.gui_reported.lock().unwrap_or_else(|p| p.into_inner());
        if *last == Some(shown) {
            return;
        }
        *last = Some(shown);
        self.send(gui_message(shown));
    }

    pub fn take_events(&self) -> Vec<Event> {
        std::mem::take(&mut *self.events.lock().unwrap_or_else(|p| p.into_inner()))
    }
}

pub fn executable_name() -> String {
    std::env::args()
        .next()
        .and_then(|a| Path::new(&a).file_name().map(|f| f.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "zestbay".into())
}

struct Joined {
    socket: UdpSocket,
    server: SocketAddr,
    early: Vec<Event>,
    server_name: String,
    path: String,
    client_id: String,
}

fn join(url: &str) -> Result<Option<Joined>, String> {
    let Some(address) = server_address(url) else {
        log::warn!("NSM: ignoring {ENV}={url}: not an osc.udp:// address");
        return Ok(None);
    };
    let Some(server) = resolve(&address) else {
        log::warn!("NSM: ignoring {ENV}={url}: the address does not resolve");
        return Ok(None);
    };
    let bind = if server.is_ipv4() { "0.0.0.0:0" } else { "[::]:0" };
    let socket = UdpSocket::bind(bind).map_err(|e| format!("NSM: could not open a socket: {e}"))?;
    socket
        .set_read_timeout(Some(Duration::from_millis(250)))
        .map_err(|e| e.to_string())?;
    let bytes = rosc::encoder::encode(&OscPacket::Message(announce_message(&executable_name(), std::process::id())))
        .map_err(|e| e.to_string())?;
    socket
        .send_to(&bytes, server)
        .map_err(|e| format!("NSM: could not reach the session manager at {url}: {e}"))?;
    log::info!("NSM: announced to {url}");

    let mut early = Vec::new();
    let mut server_name = String::new();
    let mut open = None;
    let deadline = Instant::now() + OPEN_TIMEOUT;
    let mut buf = [0u8; 65536];
    while open.is_none() && Instant::now() < deadline {
        let n = match socket.recv_from(&mut buf) {
            Ok((n, _)) => n,
            Err(_) => continue,
        };
        for msg in decode(&buf[..n]) {
            match parse(&msg) {
                Some(Event::AnnounceReply { server: name, capabilities }) => {
                    log::info!("NSM: under {name} (server capabilities {capabilities})");
                    server_name = name;
                }
                Some(Event::AnnounceError { code, message }) => {
                    return Err(format!("NSM: the session manager refused ZestBay ({code}): {message}"));
                }
                Some(Event::Open { path, display_name, client_id }) => open = Some((path, display_name, client_id)),
                Some(other) => early.push(other),
                None => log::debug!("NSM: ignoring {}", msg.addr),
            }
        }
    }
    let Some((path, display_name, client_id)) = open else {
        return Err("NSM: the session manager never told ZestBay which session to open".into());
    };
    log::info!("NSM: opening {path} as {client_id} (\"{display_name}\")");

    socket.set_read_timeout(None).map_err(|e| e.to_string())?;
    Ok(Some(Joined { socket, server, early, server_name, path, client_id }))
}

pub fn start() -> Result<Option<&'static Nsm>, String> {
    let Ok(url) = std::env::var(ENV) else {
        return Ok(None);
    };
    let Some(Joined { socket, server, early, server_name, path, client_id }) = join(&url)? else {
        return Ok(None);
    };
    let reader = socket.try_clone().map_err(|e| e.to_string())?;
    let events = Arc::new(Mutex::new(early));
    let queue = events.clone();
    std::thread::Builder::new()
        .name("nsm".into())
        .spawn(move || {
            let mut buf = [0u8; 65536];
            loop {
                let n = match reader.recv_from(&mut buf) {
                    Ok((n, _)) => n,
                    Err(e) => {
                        log::warn!("NSM: lost the session manager socket: {e}");
                        return;
                    }
                };
                for msg in decode(&buf[..n]) {
                    match parse(&msg) {
                        Some(ev) => {
                            queue.lock().unwrap_or_else(|p| p.into_inner()).push(ev);
                            crate::wake::request();
                        }
                        None => log::debug!("NSM: ignoring {}", msg.addr),
                    }
                }
            }
        })
        .map_err(|e| e.to_string())?;

    let nsm = Nsm {
        socket,
        server,
        events,
        gui_reported: Mutex::new(None),
        path: PathBuf::from(path),
        client_id,
        server_name,
    };
    let _ = NSM.set(nsm);
    Ok(NSM.get())
}

pub fn gui_visible(session_dir: &Path) -> bool {
    std::fs::read_to_string(session_dir.join(GUI_FILE))
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .and_then(|v| v.get("guiVisible").and_then(serde_json::Value::as_bool))
        .unwrap_or(false)
}

pub fn remember_gui(session_dir: &Path, visible: bool) -> std::io::Result<()> {
    let text = serde_json::json!({ "guiVisible": visible }).to_string();
    std::fs::write(session_dir.join(GUI_FILE), text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_server_url() {
        assert_eq!(server_address("osc.udp://studio.local:11287/").as_deref(), Some("studio.local:11287"));
        assert_eq!(server_address("osc.udp://127.0.0.1:7000").as_deref(), Some("127.0.0.1:7000"));
        assert_eq!(server_address("osc.tcp://host:1/"), None);
        assert_eq!(server_address("osc.udp://host/"), None);
        assert_eq!(server_address("osc.udp://:99/"), None);
    }

    #[test]
    fn prefers_ipv4_for_the_server() {
        let v4: SocketAddr = "127.0.1.1:9".parse().unwrap();
        let v6: SocketAddr = "[::1]:9".parse().unwrap();
        assert_eq!(prefer_ipv4(vec![v6, v4]), Some(v4));
        assert_eq!(prefer_ipv4(vec![v6]), Some(v6));
        assert_eq!(prefer_ipv4(vec![]), None);
    }

    #[test]
    fn joins_a_server_that_answers_from_another_address() {
        let server = UdpSocket::bind("0.0.0.0:0").unwrap();
        server.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let url = format!("osc.udp://127.0.1.1:{}/", server.local_addr().unwrap().port());
        let client = std::thread::spawn(move || join(&url));
        let mut buf = [0u8; 4096];
        let (n, from) = server.recv_from(&mut buf).unwrap();
        assert_eq!(decode(&buf[..n])[0].addr, "/nsm/server/announce");
        let s = |v: &str| OscType::String(v.into());
        for msg in [
            message("/reply", vec![s("/nsm/server/announce"), s("hi"), s("Test Manager"), s("")]),
            message("/nsm/client/open", vec![s("/s/ZestBay.nABC"), s("ZestBay"), s("ZestBay.nABC")]),
        ] {
            let bytes = rosc::encoder::encode(&OscPacket::Message(msg)).unwrap();
            server.send_to(&bytes, from).unwrap();
        }
        let joined = client.join().unwrap().unwrap().unwrap();
        assert_eq!(joined.server_name, "Test Manager");
        assert_eq!(joined.path, "/s/ZestBay.nABC");
        assert_eq!(joined.client_id, "ZestBay.nABC");
    }

    #[test]
    fn announces_with_the_spec_arguments() {
        let m = announce_message("zestbay", 42);
        assert_eq!(m.addr, "/nsm/server/announce");
        assert_eq!(
            m.args,
            vec![
                OscType::String("ZestBay".into()),
                OscType::String(":optional-gui:".into()),
                OscType::String("zestbay".into()),
                OscType::Int(1),
                OscType::Int(1),
                OscType::Int(42),
            ]
        );
    }

    #[test]
    fn parses_server_messages() {
        let s = |v: &str| OscType::String(v.into());
        assert_eq!(
            parse(&message("/reply", vec![s("/nsm/server/announce"), s("hi"), s("RaySession"), s(":server-control:")])),
            Some(Event::AnnounceReply { server: "RaySession".into(), capabilities: ":server-control:".into() })
        );
        assert_eq!(
            parse(&message("/error", vec![s("/nsm/server/announce"), OscType::Int(-2), s("too new")])),
            Some(Event::AnnounceError { code: -2, message: "too new".into() })
        );
        assert_eq!(
            parse(&message("/nsm/client/open", vec![s("/s/ZestBay.nABC"), s("ZestBay"), s("ZestBay.nABC")])),
            Some(Event::Open {
                path: "/s/ZestBay.nABC".into(),
                display_name: "ZestBay".into(),
                client_id: "ZestBay.nABC".into()
            })
        );
        assert_eq!(parse(&message("/nsm/client/open", vec![])), None);
        assert_eq!(parse(&message("/nsm/client/save", vec![])), Some(Event::Save));
        assert_eq!(parse(&message("/nsm/client/show_optional_gui", vec![])), Some(Event::ShowGui));
        assert_eq!(parse(&message("/nsm/client/hide_optional_gui", vec![])), Some(Event::HideGui));
        assert_eq!(parse(&message("/nsm/client/session_is_loaded", vec![])), Some(Event::SessionLoaded));
        assert_eq!(parse(&message("/reply", vec![s("/nsm/client/save"), s("ok")])), None);
        assert_eq!(parse(&message("/something/else", vec![])), None);
    }

    #[test]
    fn replies_match_the_spec() {
        let r = reply_message("/nsm/client/save", "Saved");
        assert_eq!(r.addr, "/reply");
        assert_eq!(r.args, vec![OscType::String("/nsm/client/save".into()), OscType::String("Saved".into())]);
        let e = error_message("/nsm/client/open", ERR_CREATE_FAILED, "nope");
        assert_eq!(e.addr, "/error");
        assert_eq!(
            e.args,
            vec![OscType::String("/nsm/client/open".into()), OscType::Int(-10), OscType::String("nope".into())]
        );
        assert_eq!(gui_message(true).addr, "/nsm/client/gui_is_shown");
        assert_eq!(gui_message(false).addr, "/nsm/client/gui_is_hidden");
    }

    #[test]
    fn remembers_the_window_per_session() {
        let dir = std::env::temp_dir().join(format!("zestbay-nsm-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!gui_visible(&dir));
        remember_gui(&dir, true).unwrap();
        assert!(gui_visible(&dir));
        remember_gui(&dir, false).unwrap();
        assert!(!gui_visible(&dir));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
