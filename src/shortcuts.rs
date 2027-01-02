use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{ObjectPath, OwnedObjectPath, OwnedValue, Value};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";
const INTERFACE: &str = "org.freedesktop.portal.GlobalShortcuts";
const REGISTRY: &str = "org.freedesktop.host.portal.Registry";
const APP_ID: &str = "zestbay";
const CONFIGURE_SINCE: u32 = 2;

pub const MASTER_PREFIX: &str = "master-volume-";

static SERIAL: AtomicU32 = AtomicU32::new(0);

pub type Wake = Box<dyn Fn() + Send>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MasterAction {
    VolumeUp,
    VolumeDown,
    Mute,
}

impl MasterAction {
    const ALL: [MasterAction; 3] = [MasterAction::VolumeUp, MasterAction::VolumeDown, MasterAction::Mute];

    fn id(self) -> &'static str {
        match self {
            MasterAction::VolumeUp => "master-volume-up",
            MasterAction::VolumeDown => "master-volume-down",
            MasterAction::Mute => "master-volume-mute",
        }
    }

    fn description(self) -> &'static str {
        match self {
            MasterAction::VolumeUp => "Master volume up",
            MasterAction::VolumeDown => "Master volume down",
            MasterAction::Mute => "Mute or unmute the master volume",
        }
    }

    fn trigger(self) -> &'static str {
        match self {
            MasterAction::VolumeUp => "XF86AudioRaiseVolume",
            MasterAction::VolumeDown => "XF86AudioLowerVolume",
            MasterAction::Mute => "XF86AudioMute",
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.id() == id)
    }

    pub fn shortcuts() -> Vec<Shortcut> {
        Self::ALL
            .into_iter()
            .map(|a| Shortcut {
                id: a.id().to_string(),
                description: a.description().to_string(),
                trigger: a.trigger().to_string(),
            })
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shortcut {
    pub id: String,
    pub description: String,
    pub trigger: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyEvent {
    pub id: String,
    pub down: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    Starting,
    Active,
    Unavailable(String),
}

struct Shared {
    events: Mutex<Vec<KeyEvent>>,
    status: Mutex<Status>,
    keys: Mutex<HashMap<String, String>>,
    stop: AtomicBool,
    can_configure: AtomicBool,
    session: Mutex<Option<(Connection, String)>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|p| p.into_inner())
}

impl Shared {
    fn stopped(&self) -> bool {
        self.stop.load(Ordering::Acquire)
    }

    fn close(&self) {
        self.stop.store(true, Ordering::Release);
        let Some((connection, path)) = lock(&self.session).take() else {
            return;
        };
        let closed = Proxy::new(&connection, DESTINATION, path.as_str(), "org.freedesktop.portal.Session")
            .and_then(|p| p.call::<_, _, ()>("Close", &()));
        if let Err(e) = closed {
            log::debug!("Closing the global shortcuts session: {e}");
        }
        if let Err(e) = connection.close() {
            log::debug!("Closing the global shortcuts connection: {e}");
        }
    }
}

pub struct Shortcuts {
    wanted: Vec<Shortcut>,
    shared: Arc<Shared>,
}

impl Shortcuts {
    pub fn start(wanted: Vec<Shortcut>, previous: Option<Shortcuts>, wake: Wake) -> Self {
        let shared = Arc::new(Shared {
            events: Mutex::new(Vec::new()),
            status: Mutex::new(Status::Starting),
            keys: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
            can_configure: AtomicBool::new(false),
            session: Mutex::new(None),
        });
        if let Some(previous) = &previous {
            previous.shared.stop.store(true, Ordering::Release);
        }
        let worker = Worker {
            wanted: wanted.clone(),
            shared: shared.clone(),
            wake,
        };
        let spawned = std::thread::Builder::new()
            .name("global-shortcuts".into())
            .spawn(move || {
                if let Some(previous) = previous {
                    previous.shared.close();
                }
                let shared = worker.shared.clone();
                let result = worker.run();
                if shared.stopped() {
                    shared.close();
                } else if let Err(e) = result {
                    log::warn!("Global shortcuts unavailable: {e}");
                    *lock(&shared.status) = Status::Unavailable(e);
                }
            });
        if let Err(e) = spawned {
            *lock(&shared.status) = Status::Unavailable(format!("could not start: {e}"));
        }
        Self { wanted, shared }
    }

    pub fn wanted(&self) -> &[Shortcut] {
        &self.wanted
    }

    pub fn take(&self) -> Vec<KeyEvent> {
        std::mem::take(&mut *lock(&self.shared.events))
    }

    pub fn status(&self) -> Status {
        lock(&self.shared.status).clone()
    }

    pub fn key(&self, id: &str) -> Option<String> {
        lock(&self.shared.keys).get(id).cloned()
    }

    pub fn can_configure(&self) -> bool {
        self.shared.can_configure.load(Ordering::Acquire) && self.status() == Status::Active
    }

    pub fn configure(&self, failed: impl FnOnce(String) + Send + 'static) {
        let Some((connection, session)) = lock(&self.shared.session).clone() else {
            return;
        };
        let spawned = std::thread::Builder::new()
            .name("global-shortcuts-configure".into())
            .spawn(move || {
                if let Err(e) = open_settings(&connection, &session) {
                    failed(format!("The desktop did not open its shortcut settings: {e}"));
                }
            });
        if let Err(e) = spawned {
            log::warn!("Could not ask for the shortcut settings: {e}");
        }
    }
}

impl Drop for Shortcuts {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Release);
        if lock(&self.shared.session).is_none() {
            return;
        }
        let shared = self.shared.clone();
        let _ = std::thread::Builder::new()
            .name("global-shortcuts-close".into())
            .spawn(move || shared.close());
    }
}

fn open_settings(connection: &Connection, session: &str) -> zbus::Result<()> {
    let session = ObjectPath::try_from(session)?;
    let options: HashMap<&str, Value> = HashMap::new();
    Proxy::new(connection, DESTINATION, PATH, INTERFACE)?.call("ConfigureShortcuts", &(session, "", options))
}

struct Worker {
    wanted: Vec<Shortcut>,
    shared: Arc<Shared>,
    wake: Wake,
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

fn assigned_keys(value: &Value) -> HashMap<String, String> {
    let items = match value {
        Value::Value(inner) => return assigned_keys(inner),
        Value::Array(items) => items,
        _ => return HashMap::new(),
    };
    items
        .iter()
        .filter_map(|item| {
            let Value::Structure(entry) = item else {
                return None;
            };
            let [id, Value::Dict(details)] = entry.fields() else {
                return None;
            };
            let key = details
                .iter()
                .find(|(name, _)| text_of(name).as_deref() == Some("trigger_description"))
                .and_then(|(_, key)| text_of(key))
                .filter(|key| !key.is_empty())?;
            Some((text_of(id)?, key))
        })
        .collect()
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
        let version = proxy
            .get_property::<u32>("version")
            .map_err(|_| "the desktop portal has no GlobalShortcuts support".to_string())?;
        self.shared.can_configure.store(version >= CONFIGURE_SINCE, Ordering::Release);
        let sender = connection
            .unique_name()
            .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
            .ok_or_else(|| "no D-Bus name".to_string())?;
        let signals = proxy.receive_all_signals().map_err(|e| e.to_string())?;
        let portal = &proxy;

        let serial = format!("{}_{}", std::process::id(), SERIAL.fetch_add(1, Ordering::Relaxed));
        let create_token = format!("zestbay_create_{serial}");
        let mut create = options(&create_token);
        let session_token = format!("zestbay_{serial}");
        create.insert("session_handle_token", Value::from(session_token.as_str()));
        let results = request(&connection, &sender, &create_token, move || {
            portal.call::<_, _, OwnedObjectPath>("CreateSession", &(create,)).map(|_| ())
        })?;
        let session = results
            .get("session_handle")
            .and_then(|v| text_of(v))
            .ok_or_else(|| "the portal returned no session".to_string())?;
        *lock(&self.shared.session) = Some((connection.clone(), session.clone()));
        if self.shared.stopped() {
            return Ok(());
        }

        self.bind(&connection, portal, &sender, &session, &serial)?;
        if self.wanted.is_empty() {
            self.shared.close();
            return Ok(());
        }

        for message in signals {
            if self.shared.stopped() {
                break;
            }
            let header = message.header();
            let Some(member) = header.member() else {
                continue;
            };
            match member.as_str() {
                "Activated" => self.key_event(&message, &session, true),
                "Deactivated" => self.key_event(&message, &session, false),
                "ShortcutsChanged" => self.keys_changed(&message, &session),
                _ => {}
            }
        }
        Ok(())
    }

    fn bind(
        &self,
        connection: &Connection,
        portal: &Proxy,
        sender: &str,
        session: &str,
        serial: &str,
    ) -> Result<(), String> {
        let session_path = ObjectPath::try_from(session).map_err(|e| e.to_string())?;
        let shortcuts: Vec<(&str, HashMap<&str, Value>)> = self
            .wanted
            .iter()
            .map(|s| {
                let mut props = HashMap::new();
                props.insert("description", Value::from(s.description.as_str()));
                if !s.trigger.is_empty() {
                    props.insert("preferred_trigger", Value::from(s.trigger.as_str()));
                }
                (s.id.as_str(), props)
            })
            .collect();
        let token = format!("zestbay_bind_{serial}");
        let bind = options(&token);
        let results = request(connection, sender, &token, move || {
            portal
                .call::<_, _, OwnedObjectPath>("BindShortcuts", &(session_path, shortcuts, "", bind))
                .map(|_| ())
        })?;
        log::info!("{} global shortcut(s) registered with the desktop portal", self.wanted.len());
        if let Some(bound) = results.get("shortcuts") {
            *lock(&self.shared.keys) = assigned_keys(bound);
        }
        *lock(&self.shared.status) = Status::Active;
        Ok(())
    }

    fn key_event(&self, message: &zbus::Message, session: &str, down: bool) {
        let body = message.body();
        let Ok((from, id, _, _)) =
            body.deserialize::<(OwnedObjectPath, String, u64, HashMap<String, OwnedValue>)>()
        else {
            return;
        };
        if from.as_str() != session {
            return;
        }
        log::debug!("Global shortcut: {id} {}", if down { "pressed" } else { "released" });
        lock(&self.shared.events).push(KeyEvent { id, down });
        (self.wake)();
    }

    fn keys_changed(&self, message: &zbus::Message, session: &str) {
        let body = message.body();
        let Ok((from, shortcuts)) =
            body.deserialize::<(OwnedObjectPath, Vec<(String, HashMap<String, OwnedValue>)>)>()
        else {
            return;
        };
        if from.as_str() != session {
            return;
        }
        *lock(&self.shared.keys) = shortcuts
            .into_iter()
            .filter_map(|(id, details)| {
                let key = details.get("trigger_description").and_then(|v| text_of(v))?;
                (!key.is_empty()).then_some((id, key))
            })
            .collect();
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
