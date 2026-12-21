use serde::Deserialize;
use serde_json::Value;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Ext {
    pub id: String,
    pub name: String,
    pub description: String,
    pub version: String,
    pub author: String,
    pub license: String,
    pub homepage: String,
    pub tags: Vec<String>,
    pub control: bool,
    pub missing: Vec<String>,
    pub compatible: bool,
    pub unmet: String,
    pub held: String,
    pub installed: bool,
    pub update: Value,
    pub enabled: bool,
    pub state: String,
    pub error: Value,
}

impl Ext {
    pub fn has_update(&self) -> bool {
        truthy(&self.update)
    }

    pub fn failed(&self) -> bool {
        match &self.error {
            Value::Null => false,
            Value::String(s) => !s.is_empty(),
            _ => true,
        }
    }

    pub fn title(&self) -> String {
        if self.version.is_empty() {
            self.name.clone()
        } else {
            format!("{} {}", self.name, self.version)
        }
    }

    pub fn update_label(&self) -> String {
        match &self.update {
            Value::String(s) => format!("update {s}"),
            _ => format!("update {}", self.version),
        }
    }

    pub fn missing_line(&self) -> String {
        if self.missing.is_empty() {
            String::new()
        } else {
            format!("Needs {}, which is not installed.", self.missing.join(", "))
        }
    }

    pub fn held_line(&self) -> String {
        if self.held.is_empty() {
            String::new()
        } else {
            format!("{}.", self.held)
        }
    }

    pub fn state_line(&self) -> String {
        if self.failed() {
            format!("{}: {}", self.state, value_text(&self.error))
        } else {
            self.state.clone()
        }
    }

    pub fn meta_line(&self) -> String {
        let mut parts = Vec::new();
        if !self.author.is_empty() {
            parts.push(format!("by {}", self.author));
        }
        if !self.license.is_empty() {
            parts.push(self.license.clone());
        }
        if !self.tags.is_empty() {
            parts.push(self.tags.join(", "));
        }
        parts.join("  \u{b7}  ")
    }

    pub fn compat_line(&self) -> String {
        if !self.compatible {
            format!("Version {} {}.", self.version, self.unmet)
        } else {
            self.missing_line()
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Last {
    pub id: String,
    pub ok: bool,
    pub message: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Catalog {
    pub state: String,
    pub error: String,
    pub entries: Vec<Ext>,
    pub busy: Option<String>,
    pub last: Option<Last>,
    pub source: String,
}

impl Catalog {
    pub fn parse(json: &str) -> Catalog {
        serde_json::from_str(json).unwrap_or_else(|e| Catalog {
            state: String::from("failed"),
            error: e.to_string(),
            ..Catalog::default()
        })
    }

    pub fn working(&self) -> bool {
        self.state == "loading" || self.busy.is_some()
    }

    pub fn busy_with(&self, id: &str) -> bool {
        self.busy.as_deref() == Some(id)
    }
}

pub fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}

fn value_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

pub fn parse_installed(json: &str) -> Vec<Ext> {
    serde_json::from_str(json).unwrap_or_default()
}

pub fn update_count(installed: &[Ext]) -> usize {
    installed.iter().filter(|e| e.has_update()).count()
}

pub fn subtitle(installed: usize, updates: usize) -> String {
    let mut out = format!("{installed} installed");
    if updates > 0 {
        out.push_str(&format!(" \u{b7} {updates}{}", if updates == 1 { " update" } else { " updates" }));
    }
    out
}

pub fn status(page: usize, action_error: &str, catalog: &Catalog) -> (String, bool) {
    let destructive = !action_error.is_empty() || (page == 1 && catalog.state == "failed");
    (status_text(page, action_error, catalog), destructive)
}

fn status_text(page: usize, action_error: &str, catalog: &Catalog) -> String {
    if !action_error.is_empty() {
        return action_error.to_string();
    }
    if page == 0 {
        return String::from(
            "Extensions are programs that add tray and node menu items and react to changes. They run as you, with your permissions. New ones stay off until you switch them on.",
        );
    }
    if catalog.state == "loading" {
        return String::from("Loading the extension list\u{2026}");
    }
    if catalog.state == "failed" {
        return format!("Could not load the extension list: {}", catalog.error);
    }
    if let Some(busy) = catalog.busy.as_deref().filter(|b| !b.is_empty()) {
        return format!("Installing {busy}\u{2026}");
    }
    if let Some(last) = catalog.last.as_ref() {
        if !last.ok {
            return format!("{}: {}", last.id, last.message);
        }
        if catalog.entries.iter().find(|e| e.id == last.id).is_some_and(|e| !e.enabled) {
            return format!(
                "{} is installed. It stays off until you switch it on under Installed.",
                last.id
            );
        }
    }
    String::from("Extensions are written by other people. Read what one does, and its code, before you install it.")
}

pub fn browse_empty_text(query: &str) -> &'static str {
    if query.is_empty() {
        "The list is empty"
    } else {
        "No extensions match"
    }
}

pub fn install_label(entry: &Ext, catalog: &Catalog) -> &'static str {
    if catalog.busy_with(&entry.id) {
        "Installing\u{2026}"
    } else if entry.installed {
        "Update"
    } else {
        "Install"
    }
}

pub fn shows_install(entry: &Ext) -> bool {
    !entry.installed || entry.has_update()
}

pub fn elide_middle(content: &str, max_width: f32, width: impl Fn(&str) -> f32) -> String {
    if width(content) <= max_width {
        return content.to_string();
    }
    let chars: Vec<char> = content.chars().collect();
    let build = |keep: usize| -> String {
        let head = keep.div_ceil(2);
        let tail = keep / 2;
        let mut s: String = chars[..head].iter().collect();
        s.push('\u{2026}');
        s.extend(chars[chars.len() - tail..].iter());
        s
    };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if width(&build(mid)) <= max_width {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    build(lo)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn entry(id: &str, extra: Value) -> Ext {
        let mut base = json!({
            "id": id, "name": id, "description": "", "version": "1.0.0", "author": "", "license": "MIT", "homepage": "",
            "tags": [], "control": false, "requires": [], "missing": [], "compatible": true, "installed": false,
            "installedVersion": null, "update": false, "enabled": false, "size": 10
        });
        if let (Some(b), Value::Object(e)) = (base.as_object_mut(), extra) {
            b.extend(e);
        }
        serde_json::from_value(base).unwrap()
    }

    fn local(id: &str, extra: Value) -> Ext {
        let mut base = json!({
            "id": id, "name": id, "version": "1.0.0", "description": "", "control": false, "installed": true,
            "enabled": false, "state": "off", "error": "", "missing": [], "update": null, "homepage": ""
        });
        if let (Some(b), Value::Object(e)) = (base.as_object_mut(), extra) {
            b.extend(e);
        }
        serde_json::from_value(base).unwrap()
    }

    fn catalog(state: &str, entries: Vec<Ext>) -> Catalog {
        Catalog {
            state: state.into(),
            entries,
            ..Catalog::default()
        }
    }

    #[test]
    fn counts_updates_and_subtitle() {
        let installed = vec![local("a", json!({"enabled": true, "state": "running"})), local("b", json!({"update": "1.1.0"}))];
        assert_eq!(update_count(&installed), 1);
        assert_eq!(subtitle(2, 1), "2 installed \u{b7} 1 update");
        assert_eq!(subtitle(3, 2), "3 installed \u{b7} 2 updates");
        assert_eq!(subtitle(0, 0), "0 installed");
        assert_eq!(installed[1].update_label(), "update 1.1.0");
    }

    #[test]
    fn working_states() {
        let mut c = Catalog::parse(r#"{"state":"loading","error":"","source":"","busy":null,"last":null,"entries":[]}"#);
        assert!(c.working());
        c.state = "ready".into();
        assert!(!c.working());
        c.busy = Some("x".into());
        assert!(c.working());
        assert!(!Catalog::parse("{}").working());
        let broken = Catalog::parse("not json");
        assert_eq!(broken.state, "failed");
        assert!(!broken.error.is_empty());
    }

    #[test]
    fn status_messages() {
        let ready = catalog("ready", vec![entry("x", json!({"installed": true}))]);
        assert_eq!(status(0, "boom", &ready), (String::from("boom"), true));
        assert!(status(0, "", &ready).0.starts_with("Extensions are programs"));
        assert!(!status(0, "", &catalog("failed", vec![])).1);
        assert_eq!(status(1, "", &catalog("loading", vec![])).0, "Loading the extension list\u{2026}");
        let mut failed = catalog("failed", vec![]);
        failed.error = "offline".into();
        assert_eq!(status(1, "", &failed), (String::from("Could not load the extension list: offline"), true));
        let mut busy = ready.clone();
        busy.busy = Some("x".into());
        assert_eq!(status(1, "", &busy).0, "Installing x\u{2026}");
        let mut bad = ready.clone();
        bad.last = Some(Last { id: "x".into(), ok: false, message: "not in the list".into() });
        assert_eq!(status(1, "", &bad).0, "x: not in the list");
        let mut good = ready.clone();
        good.last = Some(Last { id: "x".into(), ok: true, message: String::new() });
        assert_eq!(
            status(1, "", &good).0,
            "x is installed. It stays off until you switch it on under Installed."
        );
        good.entries[0].enabled = true;
        assert!(status(1, "", &good).0.starts_with("Extensions are written by other people."));
    }

    #[test]
    fn browse_buttons() {
        let c = catalog("ready", vec![]);
        let update = entry("a", json!({"installed": true, "installedVersion": "1.0.0", "version": "1.1.0", "update": true}));
        let incompatible = entry("b", json!({"compatible": false, "unmet": "needs ZestBay 9.0 or newer (this is 1.6.5)"}));
        let plain = entry("c", json!({"installed": true}));
        assert!(shows_install(&update));
        assert_eq!(install_label(&update, &c), "Update");
        assert!(shows_install(&incompatible));
        assert_eq!(install_label(&incompatible, &c), "Install");
        assert!(!shows_install(&plain));
        let mut busy = c.clone();
        busy.busy = Some("b".into());
        assert_eq!(install_label(&incompatible, &busy), "Installing\u{2026}");
        assert_eq!(incompatible.compat_line(), "Version 1.0.0 needs ZestBay 9.0 or newer (this is 1.6.5).");
        assert_eq!(plain.held_line(), "");
        assert_eq!(local("d", json!({"held": "Version 2 needs ZestBay 9.0 or newer"})).held_line(), "Version 2 needs ZestBay 9.0 or newer.");
        assert_eq!(update.update_label(), "update 1.1.0");
    }

    #[test]
    fn entry_lines() {
        let e = entry("a", json!({"author": "Me", "tags": ["midi", "tray"], "missing": ["jq", "curl"]}));
        assert_eq!(e.meta_line(), "by Me  \u{b7}  MIT  \u{b7}  midi, tray");
        assert_eq!(e.compat_line(), "Needs jq, curl, which is not installed.");
        assert_eq!(e.title(), "a 1.0.0");
        let bare = entry("b", json!({"license": "", "version": ""}));
        assert_eq!(bare.meta_line(), "");
        assert_eq!(bare.title(), "b");
        let failed = local("c", json!({"state": "stopped", "error": "exit 1"}));
        assert!(failed.failed());
        assert_eq!(failed.state_line(), "stopped: exit 1");
        let fine = local("d", json!({"state": "running"}));
        assert!(!fine.failed());
        assert_eq!(fine.state_line(), "running");
        assert_eq!(browse_empty_text(""), "The list is empty");
        assert_eq!(browse_empty_text("x"), "No extensions match");
    }

    #[test]
    fn middle_elision() {
        let w = |s: &str| s.chars().count() as f32;
        assert_eq!(elide_middle("abcdef", 10.0, w), "abcdef");
        assert_eq!(elide_middle("abcdefghij", 5.0, w), "ab\u{2026}ij");
        assert_eq!(elide_middle("abcdefghij", 6.0, w), "abc\u{2026}ij");
        assert_eq!(elide_middle("abc", 0.0, w), "\u{2026}");
    }
}
