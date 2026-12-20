use std::collections::HashMap;
use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::net::Shutdown;
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TrySendError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use zestbay_ctl::{Request, Response};

const REPLY_TIMEOUT: Duration = Duration::from_secs(20);
const OUTBOX: usize = 512;

pub type ConnId = u64;

struct Conn {
    outbox: SyncSender<String>,
    stream: UnixStream,
    events: Option<Vec<String>>,
}

#[derive(Default)]
struct Shared {
    queue: Mutex<Vec<Pending>>,
    conns: Mutex<HashMap<ConnId, Conn>>,
    closed: Mutex<Vec<ConnId>>,
    next_id: AtomicU64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

pub struct Pending {
    pub request: Request,
    pub conn: ConnId,
    reply: Sender<Response>,
}

impl Pending {
    pub fn respond(self, response: Response) {
        let _ = self.reply.send(response);
    }
}

#[derive(Debug)]
pub enum StartError {
    AlreadyRunning,
    Io(std::io::Error),
}

impl std::fmt::Display for StartError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StartError::AlreadyRunning => write!(f, "another ZestBay is already using the control socket"),
            StartError::Io(e) => write!(f, "{e}"),
        }
    }
}

pub struct ControlServer {
    path: PathBuf,
    shared: Arc<Shared>,
}

impl ControlServer {
    pub fn start(path: &Path) -> Result<Self, StartError> {
        if let Some(dir) = path.parent() {
            std::fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(dir)
                .map_err(StartError::Io)?;
        }
        if path.exists() {
            if UnixStream::connect(path).is_ok() {
                return Err(StartError::AlreadyRunning);
            }
            std::fs::remove_file(path).map_err(StartError::Io)?;
        }
        let listener = UnixListener::bind(path).map_err(StartError::Io)?;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
            .map_err(StartError::Io)?;
        let shared = Arc::new(Shared::default());
        let accept_shared = shared.clone();
        std::thread::Builder::new()
            .name("zbctl-accept".into())
            .spawn(move || accept_loop(listener, accept_shared))
            .map_err(StartError::Io)?;
        log::info!("Control socket: {}", path.display());
        Ok(Self {
            path: path.to_path_buf(),
            shared,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn drain(&self) -> Vec<Pending> {
        std::mem::take(&mut *lock(&self.shared.queue))
    }

    pub fn take_closed(&self) -> Vec<ConnId> {
        std::mem::take(&mut *lock(&self.shared.closed))
    }

    pub fn subscribe(&self, conn: ConnId, events: Vec<String>) -> bool {
        match lock(&self.shared.conns).get_mut(&conn) {
            Some(c) => {
                c.events = Some(events);
                true
            }
            None => false,
        }
    }

    pub fn has_subscribers(&self) -> bool {
        lock(&self.shared.conns).values().any(|c| c.events.is_some())
    }

    pub fn publish(&self, event: &serde_json::Value) {
        let name = event["event"].as_str().unwrap_or_default();
        let Ok(mut text) = serde_json::to_string(event) else {
            return;
        };
        text.push('\n');
        let mut conns = lock(&self.shared.conns);
        let targets: Vec<ConnId> = conns
            .iter()
            .filter(|(_, c)| c.events.as_ref().is_some_and(|f| zestbay_ctl::ext::event_matches(name, f)))
            .map(|(id, _)| *id)
            .collect();
        for id in targets {
            deliver(&mut conns, id, text.clone());
        }
    }

    pub fn send_to(&self, conn: ConnId, event: &serde_json::Value) -> bool {
        let Ok(mut text) = serde_json::to_string(event) else {
            return false;
        };
        text.push('\n');
        deliver(&mut lock(&self.shared.conns), conn, text)
    }

    pub fn disconnect(&self, conn: ConnId) {
        if let Some(c) = lock(&self.shared.conns).remove(&conn) {
            let _ = c.stream.shutdown(Shutdown::Both);
        }
    }
}

fn deliver(conns: &mut HashMap<ConnId, Conn>, id: ConnId, text: String) -> bool {
    let Some(conn) = conns.get(&id) else {
        return false;
    };
    match conn.outbox.try_send(text) {
        Ok(()) => true,
        Err(TrySendError::Full(_)) => {
            log::warn!("Control socket: client {id} is not reading its events; closing it");
            if let Some(c) = conns.remove(&id) {
                let _ = c.stream.shutdown(Shutdown::Both);
            }
            false
        }
        Err(TrySendError::Disconnected(_)) => {
            conns.remove(&id);
            false
        }
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn accept_loop(listener: UnixListener, shared: Arc<Shared>) {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let shared = shared.clone();
                let _ = std::thread::Builder::new()
                    .name("zbctl-client".into())
                    .spawn(move || serve_client(stream, shared));
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => {
                log::warn!("Control socket: accept failed: {e}");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn write_outbox(mut writer: UnixStream, outbox: Receiver<String>) {
    let _ = writer.set_write_timeout(Some(Duration::from_secs(5)));
    for text in outbox {
        if writer.write_all(text.as_bytes()).is_err() {
            let _ = writer.shutdown(Shutdown::Both);
            return;
        }
    }
}

fn serve_client(stream: UnixStream, shared: Arc<Shared>) {
    let (Ok(writer), Ok(handle)) = (stream.try_clone(), stream.try_clone()) else {
        return;
    };
    let id = shared.next_id.fetch_add(1, Ordering::Relaxed) + 1;
    let (outbox, inbox) = mpsc::sync_channel::<String>(OUTBOX);
    if std::thread::Builder::new()
        .name("zbctl-writer".into())
        .spawn(move || write_outbox(writer, inbox))
        .is_err()
    {
        return;
    }
    lock(&shared.conns).insert(
        id,
        Conn {
            outbox: outbox.clone(),
            stream: handle,
            events: None,
        },
    );
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match (&mut reader).take(zestbay_ctl::MAX_LINE as u64).read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        let (tag, parsed) = parse_line(&line);
        let mut response = match parsed {
            Ok(request) => dispatch(&shared, id, request),
            Err(e) => Response::err(e),
        };
        response.id = tag;
        let mut text = serde_json::to_string(&response)
            .unwrap_or_else(|_| r#"{"ok":false,"error":"could not encode the reply"}"#.to_string());
        text.push('\n');
        if outbox.send(text).is_err() {
            break;
        }
    }
    lock(&shared.conns).remove(&id);
    lock(&shared.closed).push(id);
    crate::wake::request();
}

fn parse_line(line: &str) -> (Option<serde_json::Value>, Result<Request, String>) {
    let mut value: serde_json::Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return (None, Err(format!("could not read the request: {e}"))),
    };
    let tag = value.as_object_mut().and_then(|o| o.remove("id"));
    let request = serde_json::from_value::<Request>(value).map_err(|e| format!("could not read the request: {e}"));
    (tag, request)
}

fn dispatch(shared: &Shared, conn: ConnId, request: Request) -> Response {
    let (tx, rx): (Sender<Response>, Receiver<Response>) = mpsc::channel();
    lock(&shared.queue).push(Pending { request, conn, reply: tx });
    crate::wake::request();
    rx.recv_timeout(REPLY_TIMEOUT)
        .unwrap_or_else(|_| Response::err("ZestBay did not answer in time"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_socket() -> (PathBuf, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("zbctl-{}-{n}", std::process::id()));
        let path = dir.join("control.sock");
        assert!(path.as_os_str().len() < 108, "test socket path too long: {}", path.display());
        (dir, path)
    }

    #[test]
    fn serves_requests_and_refuses_a_second_server() {
        let (dir, path) = test_socket();
        let server = ControlServer::start(&path).unwrap();
        assert!(matches!(ControlServer::start(&path), Err(StartError::AlreadyRunning)));
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);

        let client = {
            let path = path.clone();
            std::thread::spawn(move || zestbay_ctl::call(&path, &Request::Status, Duration::from_secs(5)))
        };
        let mut served = false;
        for _ in 0..200 {
            for pending in server.drain() {
                assert_eq!(pending.request, Request::Status);
                pending.respond(Response::ok(serde_json::json!({"fine": true})));
                served = true;
            }
            if served {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let reply = client.join().unwrap().unwrap();
        assert!(reply.ok);
        assert_eq!(reply.data["fine"], true);

        drop(server);
        assert!(!path.exists());
        let stale = UnixListener::bind(&path).unwrap();
        drop(stale);
        assert!(path.exists());
        let again = ControlServer::start(&path).unwrap();
        drop(again);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn request_ids_come_back_with_the_reply() {
        let (tag, req) = parse_line(r#"{"cmd":"status","id":7}"#);
        assert_eq!(tag, Some(serde_json::json!(7)));
        assert_eq!(req.unwrap(), Request::Status);
        let (tag, req) = parse_line(r#"{"cmd":"node","node":"x","id":"a"}"#);
        assert_eq!(tag, Some(serde_json::json!("a")));
        assert!(req.is_ok());
        let (tag, req) = parse_line(r#"{"cmd":"nope","id":1}"#);
        assert_eq!(tag, Some(serde_json::json!(1)));
        assert!(req.unwrap_err().contains("could not read"));
        let (tag, req) = parse_line("{");
        assert!(tag.is_none() && req.is_err());
        let mut r = Response::ok(serde_json::Value::Null);
        r.id = Some(serde_json::json!(3));
        assert_eq!(serde_json::to_string(&r).unwrap(), r#"{"id":3,"ok":true}"#);
        assert_eq!(serde_json::to_string(&Response::ok(serde_json::Value::Null)).unwrap(), r#"{"ok":true}"#);
    }

    fn serve_until<F: FnMut(&ControlServer, Pending) -> bool>(server: &ControlServer, mut f: F) {
        for _ in 0..500 {
            for pending in server.drain() {
                if f(server, pending) {
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("no request arrived");
    }

    #[test]
    fn subscribers_get_matching_events_and_direct_messages() {
        let (dir, path) = test_socket();
        let server = ControlServer::start(&path).unwrap();
        assert!(!server.has_subscribers());

        let watcher = {
            let path = path.clone();
            std::thread::spawn(move || {
                let mut watch = zestbay_ctl::ext::Watch::open(&path, &["node".to_string()]).unwrap();
                let first = watch.next_event().unwrap();
                let second = watch.next_event().unwrap();
                (first, second)
            })
        };
        let mut conn = 0;
        serve_until(&server, |server, pending| {
            let Request::Subscribe { events } = pending.request.clone() else {
                return false;
            };
            conn = pending.conn;
            assert!(server.subscribe(pending.conn, events));
            pending.respond(Response::ok(serde_json::Value::Null));
            true
        });
        assert!(server.has_subscribers());
        server.publish(&serde_json::json!({"event": "plugin-added", "plugin": {"id": 1}}));
        server.publish(&serde_json::json!({"event": "node-added", "node": {"id": 7}}));
        assert!(server.send_to(conn, &serde_json::json!({"event": "menu-item", "item": "a"})));
        let (first, second) = watcher.join().unwrap();
        assert_eq!(first["event"], "node-added");
        assert_eq!(first["node"]["id"], 7);
        assert_eq!(second["event"], "menu-item");

        server.disconnect(conn);
        assert!(!server.send_to(conn, &serde_json::json!({"event": "x"})));
        let mut closed = Vec::new();
        for _ in 0..200 {
            closed.extend(server.take_closed());
            if !closed.is_empty() {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(closed, vec![conn]);
        drop(server);
        std::fs::remove_dir_all(dir).unwrap();
    }
}
