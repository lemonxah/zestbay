use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub const MANIFEST_FILE: &str = "extension.json";

fn one() -> u32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Manifest {
    pub name: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub version: String,
    pub command: Vec<String>,
    #[serde(default = "one")]
    pub protocol: u32,
    #[serde(default)]
    pub permissions: Vec<String>,
    #[serde(default)]
    pub requires: Vec<String>,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub license: String,
    #[serde(default)]
    pub homepage: String,
    #[serde(default)]
    pub tags: Vec<String>,
}

impl Manifest {
    pub fn can_control(&self) -> bool {
        self.permissions.iter().any(|p| p == "control")
    }

    fn check(self) -> Result<Self, String> {
        if self.name.trim().is_empty() {
            return Err("its extension.json has no name".into());
        }
        if self.command.first().is_none_or(|c| c.trim().is_empty()) {
            return Err("its extension.json has no command to run".into());
        }
        if self.protocol > zestbay_ctl::ext::PROTOCOL {
            return Err(format!(
                "it needs a newer ZestBay (extension protocol {}, this ZestBay has {})",
                self.protocol,
                zestbay_ctl::ext::PROTOCOL
            ));
        }
        if let Some(p) = self.permissions.iter().find(|p| p.as_str() != "control") {
            return Err(format!("its extension.json asks for an unknown permission \"{p}\""));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installed {
    pub id: String,
    pub dir: PathBuf,
    pub manifest: Result<Manifest, String>,
}

impl Installed {
    pub fn name(&self) -> &str {
        self.manifest.as_ref().map(|m| m.name.as_str()).unwrap_or(&self.id)
    }
}

pub fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !id.starts_with('.')
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

pub fn read(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join(MANIFEST_FILE);
    let text = std::fs::read_to_string(&path).map_err(|e| format!("could not read {}: {e}", path.display()))?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|e| format!("its extension.json is not valid: {e}"))?;
    manifest.check()
}

pub fn scan(root: &Path) -> Vec<Installed> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut found: Vec<Installed> = entries
        .flatten()
        .filter(|e| e.path().is_dir())
        .filter_map(|e| {
            let id = e.file_name().to_str()?.to_string();
            if !valid_id(&id) || !e.path().join(MANIFEST_FILE).exists() {
                return None;
            }
            let dir = e.path();
            Some(Installed { manifest: read(&dir), id, dir })
        })
        .collect();
    found.sort_by(|a, b| a.id.cmp(&b.id));
    found
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct EnabledFile {
    #[serde(default)]
    enabled: BTreeSet<String>,
}

pub fn load_enabled(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|t| serde_json::from_str::<EnabledFile>(&t).ok())
        .map(|f| f.enabled)
        .unwrap_or_default()
}

pub fn enabled_json(enabled: &BTreeSet<String>) -> String {
    serde_json::to_string_pretty(&EnabledFile { enabled: enabled.clone() }).unwrap_or_else(|_| "{}".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zestbay-ext-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(root: &Path, id: &str, json: &str) {
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(MANIFEST_FILE), json).unwrap();
    }

    #[test]
    fn ids_are_plain_names() {
        assert!(valid_id("chain-switcher"));
        assert!(valid_id("my_ext.2"));
        assert!(!valid_id(""));
        assert!(!valid_id(".hidden"));
        assert!(!valid_id("a b"));
        assert!(!valid_id("a/b"));
    }

    #[test]
    fn scan_reads_good_and_reports_bad_manifests() {
        let root = temp();
        write(&root, "good", r#"{"name":"Good","command":["./run"],"permissions":["control"]}"#);
        write(&root, "nocmd", r#"{"name":"No command","command":[]}"#);
        write(&root, "future", r#"{"name":"Future","command":["x"],"protocol":99}"#);
        write(&root, "perm", r#"{"name":"Perm","command":["x"],"permissions":["root"]}"#);
        write(&root, "broken", "{");
        std::fs::create_dir_all(root.join("empty")).unwrap();
        let found = scan(&root);
        let ids: Vec<&str> = found.iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, ["broken", "future", "good", "nocmd", "perm"]);
        let good = found.iter().find(|i| i.id == "good").unwrap();
        let m = good.manifest.as_ref().unwrap();
        assert!(m.can_control());
        assert_eq!(m.protocol, 1);
        assert_eq!(good.name(), "Good");
        assert!(found.iter().find(|i| i.id == "future").unwrap().manifest.as_ref().unwrap_err().contains("newer"));
        assert!(found.iter().find(|i| i.id == "nocmd").unwrap().manifest.is_err());
        assert!(found.iter().find(|i| i.id == "perm").unwrap().manifest.is_err());
        let broken = found.iter().find(|i| i.id == "broken").unwrap();
        assert!(broken.manifest.is_err());
        assert_eq!(broken.name(), "broken");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn enabled_list_round_trips() {
        let root = temp();
        let path = root.join("extensions.json");
        assert!(load_enabled(&path).is_empty());
        let set: BTreeSet<String> = ["b".to_string(), "a".to_string()].into();
        std::fs::write(&path, enabled_json(&set)).unwrap();
        assert_eq!(load_enabled(&path), set);
        std::fs::remove_dir_all(root).unwrap();
    }
}
