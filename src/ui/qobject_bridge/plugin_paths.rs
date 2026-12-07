use super::*;
use crate::plugin::paths::{self, Format};

impl qobject::AppController {
    pub fn get_plugin_paths_json(self: Pin<&mut Self>) -> QString {
        let cfg = &self.rust().prefs.plugin_paths;
        let describe = |dir: &std::path::Path| {
            serde_json::json!({
                "path": dir.to_string_lossy(),
                "exists": dir.is_dir(),
            })
        };
        let formats: Vec<serde_json::Value> = Format::ALL
            .into_iter()
            .map(|format| {
                let saved = cfg.get(format);
                serde_json::json!({
                    "key": format.key(),
                    "label": format.label(),
                    "env_var": format.env_var(),
                    "extra": saved.extra.iter().map(|d| serde_json::json!({
                        "path": d,
                        "exists": paths::expand(d).is_dir(),
                    })).collect::<Vec<_>>(),
                    "standard": saved.standard,
                    "standard_overridden": paths::standard_disabled_by_override(),
                    "env_replaces_standard": paths::env_replaces_standard(format),
                    "standard_dirs": format.standard_dirs().iter().map(|d| describe(&paths::expand(d))).collect::<Vec<_>>(),
                    "env_dirs": paths::env_dirs(format).iter().map(|d| describe(d)).collect::<Vec<_>>(),
                    "cli_dirs": paths::override_dirs(format).iter().map(|d| describe(d)).collect::<Vec<_>>(),
                })
            })
            .collect();
        QString::from(&serde_json::Value::Array(formats).to_string())
    }

    pub fn add_plugin_path(mut self: Pin<&mut Self>, format: QString, path: QString) -> QString {
        let Some(format) = Format::from_key(&format.to_string()) else {
            return QString::from("Unknown plugin format.");
        };
        let path = normalize(&path.to_string());
        if path.is_empty() {
            return QString::from("Enter a folder.");
        }
        if !(path.starts_with('/') || path == "~" || path.starts_with("~/")) {
            return QString::from("Use a full path, starting with / or ~/.");
        }
        let expanded = paths::expand(&path);
        if format == Format::Lv2 && expanded.extension().is_some_and(|e| e == "lv2") {
            return QString::from("Add the folder that contains the .lv2 bundles, not a bundle itself.");
        }
        if expanded.exists() && !expanded.is_dir() {
            return QString::from("That is a file, not a folder.");
        }
        {
            let mut rust = self.as_mut().rust_mut();
            let entry = rust.prefs.plugin_paths.get_mut(format);
            if entry.extra.iter().any(|d| paths::expand(d) == expanded) {
                return QString::from("That folder is already in the list.");
            }
            entry.extra.push(path.clone());
        }
        log::info!("{} plugin folder added: {}", format.label(), path);
        self.as_mut().plugin_paths_changed();
        QString::from("")
    }

    pub fn remove_plugin_path(mut self: Pin<&mut Self>, format: QString, path: QString) {
        let Some(format) = Format::from_key(&format.to_string()) else {
            return;
        };
        let path = path.to_string();
        let removed = {
            let mut rust = self.as_mut().rust_mut();
            let entry = rust.prefs.plugin_paths.get_mut(format);
            let before = entry.extra.len();
            entry.extra.retain(|d| *d != path);
            entry.extra.len() != before
        };
        if removed {
            log::info!("{} plugin folder removed: {}", format.label(), path);
            self.as_mut().plugin_paths_changed();
        }
    }

    pub fn set_plugin_standard_paths(mut self: Pin<&mut Self>, format: QString, enabled: bool) {
        let Some(format) = Format::from_key(&format.to_string()) else {
            return;
        };
        let changed = {
            let mut rust = self.as_mut().rust_mut();
            let entry = rust.prefs.plugin_paths.get_mut(format);
            std::mem::replace(&mut entry.standard, enabled) != enabled
        };
        if changed {
            log::info!(
                "{} standard plugin folders: {}",
                format.label(),
                if enabled { "on" } else { "off" }
            );
            self.as_mut().plugin_paths_changed();
        }
    }

    pub(super) fn plugin_paths_changed(mut self: Pin<&mut Self>) {
        paths::set_config(self.rust().prefs.plugin_paths.clone());
        save_preferences(&self.rust().prefs);
        self.as_mut().rescan_plugins();
    }
}

fn normalize(path: &str) -> String {
    let path = path.trim();
    let path = path.strip_prefix("file://").unwrap_or(path);
    let path = percent_decode(path);
    let trimmed = path.trim_end_matches('/');
    if trimmed.is_empty() && path.starts_with('/') {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex(bytes[i + 1]), hex(bytes[i + 2]))
        {
            out.push((hi * 16 + lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| s.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_dialog_urls_become_paths() {
        assert_eq!(normalize("file:///opt/My%20Plugins/"), "/opt/My Plugins");
        assert_eq!(normalize("  ~/plugins/clap/ "), "~/plugins/clap");
        assert_eq!(normalize("/"), "/");
        assert_eq!(normalize("/tmp/100%"), "/tmp/100%");
    }
}
