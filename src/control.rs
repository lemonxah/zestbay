use std::io::{BufRead, BufReader, ErrorKind, Read, Write};
use std::os::unix::fs::{DirBuilderExt, PermissionsExt};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;

pub use zestbay_ctl::{Request, Response};

const REPLY_TIMEOUT: Duration = Duration::from_secs(20);

pub struct Pending {
    pub request: Request,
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
    queue: Arc<Mutex<Vec<Pending>>>,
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
        let queue: Arc<Mutex<Vec<Pending>>> = Arc::new(Mutex::new(Vec::new()));
        let accept_queue = queue.clone();
        std::thread::Builder::new()
            .name("zbctl-accept".into())
            .spawn(move || accept_loop(listener, accept_queue))
            .map_err(StartError::Io)?;
        log::info!("Control socket: {}", path.display());
        Ok(Self {
            path: path.to_path_buf(),
            queue,
        })
    }

    pub fn drain(&self) -> Vec<Pending> {
        std::mem::take(&mut *self.queue.lock().unwrap_or_else(|e| e.into_inner()))
    }
}

impl Drop for ControlServer {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn accept_loop(listener: UnixListener, queue: Arc<Mutex<Vec<Pending>>>) {
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => {
                let queue = queue.clone();
                let _ = std::thread::Builder::new()
                    .name("zbctl-client".into())
                    .spawn(move || serve_client(stream, queue));
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => {
                log::warn!("Control socket: accept failed: {e}");
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }
}

fn serve_client(stream: UnixStream, queue: Arc<Mutex<Vec<Pending>>>) {
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let _ = writer.set_write_timeout(Some(Duration::from_secs(5)));
    let mut reader = BufReader::new(stream);
    loop {
        let mut line = String::new();
        match (&mut reader).take(zestbay_ctl::MAX_LINE as u64).read_line(&mut line) {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if line.trim().is_empty() {
            continue;
        }
        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => dispatch(&queue, request),
            Err(e) => Response::err(format!("could not read the request: {e}")),
        };
        let mut text = serde_json::to_string(&response)
            .unwrap_or_else(|_| r#"{"ok":false,"error":"could not encode the reply"}"#.to_string());
        text.push('\n');
        if writer.write_all(text.as_bytes()).is_err() {
            return;
        }
    }
}

fn dispatch(queue: &Arc<Mutex<Vec<Pending>>>, request: Request) -> Response {
    let (tx, rx): (Sender<Response>, Receiver<Response>) = mpsc::channel();
    queue
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(Pending { request, reply: tx });
    rx.recv_timeout(REPLY_TIMEOUT)
        .unwrap_or_else(|_| Response::err("ZestBay did not answer in time"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serves_requests_and_refuses_a_second_server() {
        let dir = std::env::temp_dir().join(format!("zestbay-control-{}", uuid::Uuid::new_v4()));
        let path = dir.join("control.sock");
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
}
