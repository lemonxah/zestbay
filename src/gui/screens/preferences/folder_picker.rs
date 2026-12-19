use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};

use iced::futures::channel::oneshot;
use iced::Task;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

const DESTINATION: &str = "org.freedesktop.portal.Desktop";
const PATH: &str = "/org/freedesktop/portal/desktop";

static SERIAL: AtomicU32 = AtomicU32::new(0);

pub type Picked = Result<Option<String>, String>;

pub fn pick<M: Send + 'static>(title: &'static str, done: impl Fn(Picked) -> M + Send + 'static) -> Task<M> {
    let (tx, rx) = oneshot::channel();
    let spawned = std::thread::Builder::new()
        .name("folder-picker".into())
        .spawn(move || {
            let _ = tx.send(choose(title));
        });
    if let Err(e) = spawned {
        let failed: Picked = Err(e.to_string());
        return Task::done(done(failed));
    }
    Task::perform(rx, move |result| done(result.unwrap_or_else(|_| Err("the folder picker stopped".into()))))
}

fn choose(title: &str) -> Picked {
    let connection = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
    let sender = connection
        .unique_name()
        .map(|n| n.as_str().trim_start_matches(':').replace('.', "_"))
        .ok_or_else(|| "no D-Bus name".to_string())?;
    let token = format!(
        "zestbay_folder_{}_{}",
        std::process::id(),
        SERIAL.fetch_add(1, Ordering::Relaxed)
    );
    let request = format!("/org/freedesktop/portal/desktop/request/{sender}/{token}");
    let waiter = Proxy::new(&connection, DESTINATION, request, "org.freedesktop.portal.Request")
        .map_err(|e| e.to_string())?;
    let mut responses = waiter.receive_signal("Response").map_err(|e| e.to_string())?;
    let chooser = Proxy::new(&connection, DESTINATION, PATH, "org.freedesktop.portal.FileChooser")
        .map_err(|e| e.to_string())?;
    let mut options: HashMap<&str, Value> = HashMap::new();
    options.insert("handle_token", Value::from(token.as_str()));
    options.insert("directory", Value::from(true));
    options.insert("modal", Value::from(true));
    chooser
        .call::<_, _, OwnedObjectPath>("OpenFile", &("", title, options))
        .map_err(|e| e.to_string())?;
    let message = responses
        .next()
        .ok_or_else(|| "the portal closed the request".to_string())?;
    let (code, results) = message
        .body()
        .deserialize::<(u32, HashMap<String, OwnedValue>)>()
        .map_err(|e| e.to_string())?;
    match code {
        0 => Ok(results.get("uris").and_then(|v| first_text(v))),
        1 => Ok(None),
        _ => Err("the desktop refused the request".into()),
    }
}

fn first_text(value: &Value) -> Option<String> {
    match value {
        Value::Value(inner) => first_text(inner),
        Value::Array(items) => items.iter().find_map(first_text),
        Value::Str(s) => Some(s.to_string()),
        _ => None,
    }
}
