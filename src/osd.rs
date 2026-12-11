use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};

use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::Value;

use crate::tray::VolumeEntry;

mod plasma;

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

fn icon_dir() -> Option<PathBuf> {
    let dir = dirs::runtime_dir()
        .unwrap_or_else(std::env::temp_dir)
        .join("zestbay")
        .join("osd");
    match std::fs::create_dir_all(&dir) {
        Ok(()) => Some(dir),
        Err(e) => {
            log::debug!("Volume pop-up icons unavailable: {e}");
            None
        }
    }
}

fn icon_name(entry: &VolumeEntry) -> (String, f64) {
    let silent = entry.muted || entry.level <= 0.0;
    let bucket = (entry.level.clamp(0.0, 1.0) * 20.0).round();
    let look = &entry.look;
    let name = format!(
        "zestvol-{}-{}-{}-{}.png",
        look.style.as_str(),
        crate::tray_icon::hex(&look.color).trim_start_matches('#'),
        look.letter.unwrap_or('_'),
        if silent { "m".to_string() } else { format!("{bucket:.0}") },
    );
    (name, if silent { 0.0 } else { bucket / 20.0 })
}

fn icon_path(dir: Option<&PathBuf>, written: &mut HashSet<String>, entry: &VolumeEntry) -> String {
    let Some(dir) = dir else { return String::new() };
    let (name, level) = icon_name(entry);
    let path = dir.join(&name);
    if !written.contains(&name) {
        let png = crate::tray_icon::png(&entry.look, level, level <= 0.0, 64);
        if std::fs::write(&path, png).is_err() {
            return String::new();
        }
        written.insert(name);
    }
    path.to_string_lossy().into_owned()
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
    let plasma = match plasma::proxy(&connection) {
        Ok(p) => Some(p),
        Err(e) => {
            log::debug!("Plasma's on-screen display unavailable: {e}");
            None
        }
    };
    let dir = icon_dir();
    let mut written = HashSet::new();
    let mut last_id: u32 = 0;
    while let Ok(mut entry) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            entry = newer;
        }
        if let Some(plasma) = &plasma {
            let icon = plasma::theme_icon(&entry).unwrap_or_else(|| icon_path(dir.as_ref(), &mut written, &entry));
            match plasma::show(plasma, &entry, &icon) {
                Ok(()) => continue,
                Err(e) => log::trace!("Plasma's on-screen display not used: {e}"),
            }
        }
        let icon = icon_path(dir.as_ref(), &mut written, &entry);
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
        let mut e = VolumeEntry {
            key: "k".into(),
            name: "Headphones".into(),
            level: 0.456,
            muted: false,
            db: false,
            db_offset: 0.0,
            look: crate::tray_icon::Look::default(),
        };
        assert_eq!(body_text(&e), "46%");
        e.muted = true;
        assert_eq!(body_text(&e), "Muted (46%)");
        e.db = true;
        assert_eq!(body_text(&e), "Muted (-20.5 dB)");
        e.muted = false;
        e.level = 0.0;
        assert_eq!(body_text(&e), "-\u{221e} dB");
    }

    #[test]
    fn icon_names_cover_the_look() {
        let mut e = VolumeEntry {
            key: "k".into(),
            name: "Mic".into(),
            level: 0.52,
            muted: false,
            db: false,
            db_offset: 0.0,
            look: crate::tray_icon::Look {
                style: crate::tray_icon::IconStyle::StudioMic,
                color: "blue".into(),
                letter: Some('M'),
            },
        };
        assert_eq!(icon_name(&e), ("zestvol-studio-mic-3b82f6-M-10.png".to_string(), 0.5));
        e.muted = true;
        assert_eq!(icon_name(&e).0, "zestvol-studio-mic-3b82f6-M-m.png");
    }
}
