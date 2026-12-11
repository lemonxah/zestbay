use std::collections::HashMap;

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

const DEFAULT_TIMEOUT: i32 = -1;

pub fn show(title: String, body: String) {
    let worker = std::thread::Builder::new().name("notify".into()).spawn(move || {
        if let Err(e) = send(&title, &body) {
            log::debug!("Notification not shown: {e}");
        }
    });
    if let Err(e) = worker {
        log::warn!("Could not start the notification thread: {e}");
    }
}

fn send(title: &str, body: &str) -> zbus::Result<()> {
    let connection = Connection::session()?;
    let proxy = Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    )?;
    let hints: HashMap<&str, Value> = HashMap::from([("desktop-entry", Value::from("zestbay"))]);
    proxy.call::<_, _, u32>(
        "Notify",
        &(
            "ZestBay",
            0u32,
            "zestbay",
            title,
            body,
            Vec::<&str>::new(),
            hints,
            DEFAULT_TIMEOUT,
        ),
    )?;
    Ok(())
}
