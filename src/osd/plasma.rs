use zbus::blocking::{Connection, Proxy};
use zbus::proxy::MethodFlags;

use crate::tray::VolumeEntry;
use crate::tray_icon::{IconStyle, ZEST};

#[derive(Debug, PartialEq)]
enum Osd {
    Bar { percent: i32, title: String },
    Muted { title: String },
    Text(String),
}

fn osd(entry: &VolumeEntry) -> Osd {
    let percent = (entry.level * 100.0).round() as i32;
    if entry.muted {
        Osd::Muted {
            title: entry.name.clone(),
        }
    } else if percent <= 0 {
        Osd::Text(format!("{}: {}", entry.name, entry.level_text()))
    } else if entry.db {
        Osd::Bar {
            percent,
            title: format!("{}: {}", entry.name, entry.level_text()),
        }
    } else {
        Osd::Bar {
            percent,
            title: entry.name.clone(),
        }
    }
}

pub fn theme_icon(entry: &VolumeEntry) -> Option<String> {
    let look = &entry.look;
    if look.color != ZEST || look.letter.is_some() {
        return None;
    }
    let base = match look.style {
        IconStyle::Speaker => "audio-volume",
        IconStyle::Microphone => "microphone-sensitivity",
        _ => return None,
    };
    let strength = if entry.muted || entry.level <= 0.0 {
        "muted"
    } else if entry.level <= 0.25 {
        "low"
    } else if entry.level <= 0.75 {
        "medium"
    } else {
        "high"
    };
    Some(format!("{base}-{strength}"))
}

pub fn proxy(connection: &Connection) -> zbus::Result<Proxy<'static>> {
    Proxy::new(
        connection,
        "org.kde.plasmashell",
        "/org/kde/osdService",
        "org.kde.osdService",
    )
}

pub fn show(proxy: &Proxy<'_>, entry: &VolumeEntry, icon: &str) -> zbus::Result<()> {
    let flags = MethodFlags::NoAutoStart.into();
    match osd(entry) {
        Osd::Bar { percent, title } => {
            proxy.call_with_flags::<_, _, ()>("mediaPlayerVolumeChanged", flags, &(percent, title.as_str(), icon))
        }
        Osd::Muted { title } => {
            proxy.call_with_flags::<_, _, ()>("mediaPlayerVolumeChanged", flags, &(0i32, title.as_str(), icon))
        }
        Osd::Text(text) => proxy.call_with_flags::<_, _, ()>("showText", flags, &(icon, text.as_str())),
    }
    .map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tray_icon::Look;

    fn entry(level: f64) -> VolumeEntry {
        VolumeEntry {
            key: "k".into(),
            name: "LSP Loudness".into(),
            level,
            muted: false,
            db: false,
            db_offset: 0.0,
            look: Look::default(),
        }
    }

    fn bar(percent: i32, title: &str) -> Osd {
        Osd::Bar {
            percent,
            title: title.into(),
        }
    }

    #[test]
    fn names_the_node_next_to_its_level() {
        let mut e = entry(0.7);
        assert_eq!(osd(&e), bar(70, "LSP Loudness"));
        e.db = true;
        assert_eq!(osd(&e), bar(70, &format!("LSP Loudness: {}", e.level_text())));
        e.muted = true;
        assert_eq!(
            osd(&e),
            Osd::Muted {
                title: "LSP Loudness".into()
            }
        );
    }

    #[test]
    fn the_bottom_of_the_range_is_not_called_muted() {
        assert_eq!(osd(&entry(0.0)), Osd::Text("LSP Loudness: 0%".into()));
        assert_eq!(osd(&entry(0.004)), Osd::Text("LSP Loudness: 0%".into()));
    }

    #[test]
    fn theme_icons_follow_the_level_until_a_look_is_picked() {
        let mut e = entry(0.2);
        assert_eq!(theme_icon(&e).as_deref(), Some("audio-volume-low"));
        e.level = 0.7;
        assert_eq!(theme_icon(&e).as_deref(), Some("audio-volume-medium"));
        e.look.style = IconStyle::Microphone;
        e.level = 1.0;
        assert_eq!(theme_icon(&e).as_deref(), Some("microphone-sensitivity-high"));
        e.muted = true;
        assert_eq!(theme_icon(&e).as_deref(), Some("microphone-sensitivity-muted"));
        e.look.letter = Some('M');
        assert_eq!(theme_icon(&e), None);
        e.look.letter = None;
        e.look.color = "blue".into();
        assert_eq!(theme_icon(&e), None);
        e.look = Look {
            style: IconStyle::Headset,
            ..Look::default()
        };
        assert_eq!(theme_icon(&e), None);
    }
}
