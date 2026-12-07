use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const APP_ID: &str = "zestbay";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShortcutAction {
    VolumeUp,
    VolumeDown,
    Mute,
}

impl ShortcutAction {
    const ALL: [ShortcutAction; 3] = [ShortcutAction::VolumeUp, ShortcutAction::VolumeDown, ShortcutAction::Mute];

    fn id(self) -> &'static str {
        match self {
            ShortcutAction::VolumeUp => "master-volume-up",
            ShortcutAction::VolumeDown => "master-volume-down",
            ShortcutAction::Mute => "master-volume-mute",
        }
    }

    fn description(self) -> &'static str {
        match self {
            ShortcutAction::VolumeUp => "Master volume up",
            ShortcutAction::VolumeDown => "Master volume down",
            ShortcutAction::Mute => "Mute or unmute the master volume",
        }
    }

    fn trigger(self) -> &'static str {
        match self {
            ShortcutAction::VolumeUp => "XF86AudioRaiseVolume",
            ShortcutAction::VolumeDown => "XF86AudioLowerVolume",
            ShortcutAction::Mute => "XF86AudioMute",
        }
    }

    fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    Active,
    Unavailable(String),
}

pub struct Shortcuts {
    actions: Arc<Mutex<Vec<ShortcutAction>>>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    session: Arc<Mutex<Option<(Connection, String)>>>,
}

impl Shortcuts {
    pub fn start() -> Self {
        let shortcuts = Self {
            actions: Arc::new(Mutex::new(Vec::new())),
            status: Arc::new(Mutex::new(Status::Starting)),
            stop: Arc::new(AtomicBool::new(false)),
            session: Arc::new(Mutex::new(None)),
        };
        let worker = Worker {
            actions: shortcuts.actions.clone(),
            status: shortcuts.status.clone(),
            stop: shortcuts.stop.clone(),
            session: shortcuts.session.clone(),
        };
        let spawned = std::thread::Builder::new()
            .name("global-shortcuts".into())
            .spawn(move || {
                let status = worker.status.clone();
                if let Err(e) = worker.run() {
                    log::warn!("Global volume shortcuts unavailable: {e}");
                    *status.lock().unwrap_or_else(|p| p.into_inner()) = Status::Unavailable(e);
                }
            });
        if let Err(e) = spawned {
            *shortcuts.status.lock().unwrap_or_else(|p| p.into_inner()) =
                Status::Unavailable(format!("could not start: {e}"));
        }
        shortcuts
    }

    pub fn take(&self) -> Vec<ShortcutAction> {
        std::mem::take(&mut *self.actions.lock().unwrap_or_else(|p| p.into_inner()))
    }

    pub fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }
}

impl Drop for Shortcuts {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        let session = self.session.lock().unwrap_or_else(|p| p.into_inner()).take();
        if let Some((connection, path)) = session {
            let _ = std::thread::Builder::new()
                .name("global-shortcuts-close".into())
                .spawn(move || {
                    let closed = Proxy::new(&connection, DESTINATION, path.as_str(), "org.freedesktop.portal.Session")
                        .and_then(|p| p.call::<_, _, ()>("Close", &()));
                    if let Err(e) = closed {
                        log::debug!("Closing the global shortcuts session: {e}");
                    }
                });
        }
    }
}

struct Worker {
    actions: Arc<Mutex<Vec<ShortcutAction>>>,
    status: Arc<Mutex<Status>>,
    stop: Arc<AtomicBool>,
    session: Arc<Mutex<Option<(Connection, String)>>>,
}

fn options(token: &str) -> HashMap<&'static str, Value<'_>> {
    let mut map = HashMap::new();
    map.insert("handle_token", Value::from(token));
    map
}

fn text_of(value: &Value) -> Option<String> {
    match value {
        Value::Value(inner) => text_of(inner),
        Value::Str(s) => Some(s.to_string()),
        Value::ObjectPath(p) => Some(p.to_string()),
        _ => None,
    }
}

impl Worker {
    fn run(self) -> Result<(), String> {
        let connection = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
        let registered = Proxy::new(&connection, DESTINATION, PATH, REGISTRY)
            .and_then(|p| p.call::<_, _, ()>("Register", &(APP_ID, HashMap::<&str, Value>::new())));
        if let Err(e) = registered {
            log::debug!("Portal app registration skipped: {e}");
        }
        let proxy = Proxy::new(&connection, DESTINATION, PATH, INTERFACE).map_err(|e| e.to_string())?;
        proxy
            .get_property::<u32>("version")
            .map_err(|_| "the desktop portal has no GlobalShortcuts support".to_string())?;
        let sender = connection
            .unique_name()
            .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
            .ok_or_else(|| "no D-Bus name".to_string())?;
        let activated = proxy.receive_signal("Activated").map_err(|e| e.to_string())?;
        let portal = &proxy;

        let pid = std::process::id();
        let create_token = format!("zestbay_create_{pid}");
        let mut create = options(&create_token);
        let session_token = format!("zestbay_{pid}");
        create.insert("session_handle_token", Value::from(session_token.as_str()));
        let results = request(&connection, &sender, &create_token, move || {
            portal.call::<_, _, OwnedObjectPath>("CreateSession", &(create,)).map(|_| ())
        })?;
        let session = results
            .get("session_handle")
            .and_then(|v| text_of(v))
            .ok_or_else(|| "the portal returned no session".to_string())?;
        *self.session.lock().unwrap_or_else(|p| p.into_inner()) = Some((connection.clone(), session.clone()));
        if self.stop.load(Ordering::Acquire) {
            return Ok(());
        }

        let session_path = ObjectPath::try_from(session.as_str()).map_err(|e| e.to_string())?;
        let shortcuts: Vec<(&str, HashMap<&str, Value>)> = ShortcutAction::ALL
            .iter()
            .map(|a| {
                let mut props = HashMap::new();
                props.insert("description", Value::from(a.description()));
                props.insert("preferred_trigger", Value::from(a.trigger()));
                (a.id(), props)
            })
            .collect();
        let bind_token = format!("zestbay_bind_{pid}");
        let bind = options(&bind_token);
        request(&connection, &sender, &bind_token, move || {
            portal
                .call::<_, _, OwnedObjectPath>("BindShortcuts", &(session_path, shortcuts, "", bind))
                .map(|_| ())
        })?;
        log::info!("Global volume shortcuts registered with the desktop portal");
        *self.status.lock().unwrap_or_else(|p| p.into_inner()) = Status::Active;

        for message in activated {
            if self.stop.load(Ordering::Acquire) {
                break;
            }
            let Ok((from, id, _, _)) = message
                .body()
                .deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
            else {
                continue;
            };
            if from.as_str() != session {
                continue;
            }
            if let Some(action) = ShortcutAction::from_id(&id) {
                log::debug!("Global shortcut: {id}");
                self.actions.lock().unwrap_or_else(|p| p.into_inner()).push(action);
            }
        }
        Ok(())
    }
}

fn request(
    connection: &Connection,
    sender: &str,
    token: &str,
    call: impl FnOnce() -> zbus::Result<()>,
) -> Result<HashMap<String, OwnedValue>, String> {
    let path = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let waiter = Proxy::new(connection, DESTINATION, path, "org.freedesktop.portal.Request").map_err(|e| e.to_string())?;
    let mut responses = waiter.receive_signal("Response").map_err(|e| e.to_string())?;
    call().map_err(|e| e.to_string())?;
    let message = responses.next().ok_or_else(|| "the portal closed the request".to_string())?;
    let (code, results) = message
        .body()
        .deserialize::<(u32, HashMap<String, OwnedValue>)>()
        .map_err(|e| e.to_string())?;
    match code {
        0 => Ok(results),
        1 => Err("the request was cancelled".into()),
        _ => Err("the desktop refused the request".into()),
    }
}
