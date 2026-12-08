use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use crate::tray::VolumeEntry;

const SYNC_TAG: &str = "zestbay-volume";
const SHOW_MS: i32 = 1500;

static ENABLED: AtomicBool = AtomicBool::new(true);
static WORKER: OnceLock<Option<Sender<VolumeEntry>>> = OnceLock::new();

pub fn set_enabled(on: bool) {
    ENABLED.store(on, Ordering::Relaxed);
}

pub fn show(entry: VolumeEntry) {
    if !ENABLED.load(Ordering::Relaxed) {
        return;
    }
    if let Some(tx) = WORKER.get_or_init(spawn) {
        let _ = tx.send(entry);
    }
}

fn spawn() -> Option<Sender<VolumeEntry>> {
    let (tx, rx) = std::sync::mpsc::channel();
    match std::thread::Builder::new()
        .name("volume-osd".into())
        .spawn(move || run(rx))
    {
        Ok(_) => Some(tx),
        Err(e) => {
            log::warn!("Could not start the volume pop-up: {e}");
            None
        }
    }
}

fn icon_paths() -> Vec<String> {
    let dir = dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("zestbay")
        .join("osd");
    if let Err(e) = std::fs::create_dir_all(&dir) {
        log::debug!("Volume pop-up icons unavailable: {e}");
        return Vec::new();
    }
    (0..4)
        .map(|state| {
            let path: PathBuf = dir.join(format!("zestvol-{state}.png"));
            match std::fs::write(&path, crate::tray::volume_png(state)) {
                Ok(()) => path.to_string_lossy().into_owned(),
                Err(_) => String::new(),
            }
        })
        .collect()
}

pub fn body_text(entry: &VolumeEntry) -> String {
    if entry.muted {
        format!("Muted ({})", entry.level_text())
    } else {
        entry.level_text()
    }
}

fn run(rx: Receiver<VolumeEntry>) {
    let connection = match Connection::session() {
        Ok(c) => c,
        Err(e) => {
            log::warn!("Volume pop-up unavailable: {e}");
            return;
        }
    };
    let proxy = match Proxy::new(
        &connection,
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
    ) {
        Ok(p) => p,
        Err(e) => {
            log::warn!("Volume pop-up unavailable: {e}");
            return;
        }
    };
    let icons = icon_paths();
    let mut last_id: u32 = 0;
    while let Ok(mut entry) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            entry = newer;
        }
        let icon = icons.get(entry.state()).cloned().unwrap_or_default();
        let percent = (entry.level * 100.0).round() as i32;
        let mut hints: HashMap<&str, Value> = HashMap::new();
        hints.insert("value", Value::from(if entry.muted { 0 } else { percent }));
        hints.insert("x-canonical-private-synchronous", Value::from(SYNC_TAG));
        hints.insert("synchronous", Value::from(SYNC_TAG));
        hints.insert("transient", Value::from(true));
        hints.insert("urgency", Value::from(0u8));
        hints.insert("category", Value::from("device"));
        if !icon.is_empty() {
            hints.insert("image-path", Value::from(icon.as_str()));
        }
        let body = body_text(&entry);
        let sent = proxy.call::<_, _, u32>(
            "Notify",
            &(
                "ZestBay",
                last_id,
                "",
                entry.name.as_str(),
                body.as_str(),
                Vec::<&str>::new(),
                hints,
                SHOW_MS,
            ),
        );
        match sent {
            Ok(id) => last_id = id,
            Err(e) => log::debug!("Volume pop-up not shown: {e}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn body_shows_percent_and_mute() {
        let mut e = VolumeEntry { key: "k".into(), name: "Headphones".into(), level: 0.456, muted: false, db: false, db_offset: 0.0 };
        assert_eq!(body_text(&e), "46%");
        e.muted = true;
        assert_eq!(body_text(&e), "Muted (46%)");
        e.db = true;
        assert_eq!(body_text(&e), "Muted (-20.5 dB)");
        e.muted = false;
        e.level = 0.0;
        assert_eq!(body_text(&e), "-\u{221e} dB");
    }
}
