use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use zestbay_ctl::{ActionDef, Card, MenuItem, NodeKind, NodeMenuItem};

use crate::control::ConnId;

pub mod catalog;
pub mod events;
pub mod manifest;
pub mod market;
pub mod supervisor;

use manifest::Installed;
use supervisor::{RunState, Supervisor};

const SUPERVISE_EVERY: Duration = Duration::from_millis(500);
const SNAPSHOT_EVERY: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, PartialEq)]
pub struct Live {
    pub conn: ConnId,
    pub id: String,
    pub name: String,
    pub control: bool,
    pub managed: bool,
    pub menu: Vec<MenuItem>,
    pub inline: bool,
    pub node_menu: Vec<NodeMenuItem>,
    pub actions: Vec<ActionDef>,
    pub cards: Vec<Card>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrayMenu {
    pub ext: String,
    pub title: String,
    pub inline: bool,
    pub items: Vec<MenuItem>,
}

pub struct Extensions {
    dir: PathBuf,
    data_dir: PathBuf,
    enabled_path: PathBuf,
    pub installed: Vec<Installed>,
    pub enabled: BTreeSet<String>,
    supervisor: Supervisor,
    pub live: Vec<Live>,
    pub catalog: catalog::Catalog,
    snapshot: Option<events::Snapshot>,
    next_supervise: Instant,
    next_snapshot: Instant,
}

pub fn extensions_dir(root: &Path) -> PathBuf {
    root.join("extensions")
}

impl Extensions {
    pub fn load(root: &Path) -> Self {
        let dir = extensions_dir(root);
        let enabled_path = root.join("extensions.json");
        let now = Instant::now();
        Self {
            installed: manifest::scan(&dir),
            enabled: manifest::load_enabled(&enabled_path),
            dir,
            data_dir: root.join("extension-data"),
            enabled_path,
            supervisor: Supervisor::default(),
            live: Vec::new(),
            catalog: catalog::Catalog::new(market::index_url()),
            snapshot: None,
            next_supervise: now,
            next_snapshot: now,
        }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn enabled_path(&self) -> &Path {
        &self.enabled_path
    }

    pub fn rescan(&mut self) {
        self.installed = manifest::scan(&self.dir);
    }

    pub fn live_by_conn(&self, conn: ConnId) -> Option<&Live> {
        self.live.iter().find(|l| l.conn == conn)
    }

    pub fn live_by_conn_mut(&mut self, conn: ConnId) -> Option<&mut Live> {
        self.live.iter_mut().find(|l| l.conn == conn)
    }

    pub fn live_by_id(&self, id: &str) -> Option<&Live> {
        self.live.iter().find(|l| l.id == id)
    }

    pub fn hello(&mut self, conn: ConnId, id: &str, protocol: u32) -> Result<Live, String> {
        if !manifest::valid_id(id) {
            return Err(format!("\"{id}\" is not a valid extension id: use letters, digits, - and _"));
        }
        if protocol > zestbay_ctl::ext::PROTOCOL {
            return Err(format!(
                "This ZestBay speaks extension protocol {}; {id} needs {protocol}.",
                zestbay_ctl::ext::PROTOCOL
            ));
        }
        if self.live.iter().any(|l| l.conn == conn && l.id != id) {
            return Err("This connection already said hello as another extension.".into());
        }
        if self.live.iter().any(|l| l.conn != conn && l.id == id) {
            return Err(format!(
                "{id} is already connected. Switch it off in Preferences \u{203a} Extensions before running it yourself."
            ));
        }
        if !self.installed.iter().any(|i| i.id == id) {
            self.rescan();
        }
        let (name, control, managed) = match self.installed.iter().find(|i| i.id == id) {
            Some(Installed { manifest: Ok(m), .. }) => (m.name.clone(), m.can_control(), true),
            Some(Installed { manifest: Err(e), .. }) => return Err(format!("{id} can't run: {e}")),
            None => (id.to_string(), true, false),
        };
        self.live.retain(|l| l.id != id);
        let live = Live {
            conn,
            id: id.to_string(),
            name,
            control,
            managed,
            menu: Vec::new(),
            inline: false,
            node_menu: Vec::new(),
            actions: Vec::new(),
            cards: Vec::new(),
        };
        self.live.push(live.clone());
        Ok(live)
    }

    pub fn closed(&mut self, conn: ConnId) -> bool {
        let before = self.live.len();
        self.live.retain(|l| l.conn != conn);
        before != self.live.len()
    }

    pub fn resolve(&self, query: &str) -> Result<String, String> {
        let q = query.trim();
        if let Some(i) = self.installed.iter().find(|i| i.id == q) {
            return Ok(i.id.clone());
        }
        if let Some(l) = self.live.iter().find(|l| l.id == q) {
            return Ok(l.id.clone());
        }
        let lower = q.to_lowercase();
        let by_name: Vec<&Installed> = self.installed.iter().filter(|i| i.name().to_lowercase() == lower).collect();
        match by_name.as_slice() {
            [one] => Ok(one.id.clone()),
            [] => {
                if let Some(l) = self.live.iter().find(|l| l.name.to_lowercase() == lower) {
                    return Ok(l.id.clone());
                }
                Err(format!("No extension \"{q}\". zbctl ext list shows the installed ones."))
            }
            _ => Err(format!("More than one extension is called \"{q}\"; use its id.")),
        }
    }

    pub fn set_enabled(&mut self, id: &str, on: bool) -> Result<bool, String> {
        if on {
            match self.installed.iter().find(|i| i.id == id) {
                Some(Installed { manifest: Ok(_), .. }) => {}
                Some(Installed { manifest: Err(e), .. }) => return Err(format!("{id} can't run: {e}")),
                None => return Err(format!("{id} is not installed in {}", self.dir.display())),
            }
        }
        let changed = if on { self.enabled.insert(id.to_string()) } else { self.enabled.remove(id) };
        if on && !changed && matches!(self.supervisor.state(id), RunState::Failed(_)) {
            self.supervisor.restart(id);
        }
        self.next_supervise = Instant::now();
        Ok(changed)
    }

    pub fn restart(&mut self, id: &str) -> Result<(), String> {
        if !self.enabled.contains(id) {
            return Err(format!("{id} is off; switch it on to start it."));
        }
        self.supervisor.restart(id);
        self.next_supervise = Instant::now();
        Ok(())
    }

    pub fn data_dir_for(&self, id: &str) -> PathBuf {
        self.data_dir.join(id)
    }

    pub fn uninstall(&mut self, id: &str) -> Result<bool, String> {
        let was_on = self.enabled.remove(id);
        self.supervisor.stop_and_wait(id);
        market::uninstall(&self.dir, id)?;
        self.rescan();
        Ok(was_on)
    }

    pub fn after_install(&mut self, id: &str) {
        self.rescan();
        if self.enabled.contains(id) {
            self.supervisor.restart(id);
            self.next_supervise = Instant::now();
        }
    }

    pub fn catalog_json(&self, query: Option<&str>) -> Value {
        self.catalog.json(query, &self.installed, &self.enabled)
    }

    pub fn enabled_json(&self) -> String {
        manifest::enabled_json(&self.enabled)
    }

    pub fn supervise(&mut self, socket: &Path, now: Instant) -> bool {
        if now < self.next_supervise {
            return false;
        }
        self.next_supervise = now + SUPERVISE_EVERY;
        let changed = self.supervisor.sync(&self.installed, &self.enabled, socket, &self.data_dir, now);
        if self.supervisor.is_stopping() {
            self.next_supervise = now;
        }
        changed
    }

    pub fn stop_all(&mut self) {
        self.supervisor.stop_all();
    }

    pub fn snapshot_due(&mut self, now: Instant) -> bool {
        if now < self.next_snapshot {
            return false;
        }
        self.next_snapshot = now + SNAPSHOT_EVERY;
        true
    }

    pub fn forget_snapshot(&mut self) {
        self.snapshot = None;
    }

    pub fn take_events(&mut self, next: events::Snapshot) -> Vec<Value> {
        let out = match self.snapshot.as_ref() {
            Some(prev) => events::diff(prev, &next),
            None => Vec::new(),
        };
        self.snapshot = Some(next);
        out
    }

    fn state_text(&self, id: &str, enabled: bool) -> (String, String) {
        let connected = self.live_by_id(id).is_some();
        let last = self.supervisor.last_exit(id).to_string();
        match self.supervisor.state(id) {
            _ if !enabled && connected && !self.supervisor.stops(id) => ("running outside ZestBay".into(), String::new()),
            _ if !enabled => ("off".into(), String::new()),
            RunState::Running if connected => ("running".into(), String::new()),
            RunState::Running => ("starting".into(), last),
            RunState::Waiting(_) => ("restarting".into(), last),
            RunState::Failed(e) => ("stopped".into(), e),
            RunState::Off => ("starting".into(), String::new()),
        }
    }

    fn live_json(live: Option<&Live>) -> Value {
        match live {
            Some(l) => json!({
                "connected": true,
                "actions": l.actions,
                "menuItems": l.menu.len(),
                "nodeMenuItems": l.node_menu.len(),
                "cards": l.cards.len(),
            }),
            None => json!({ "connected": false, "actions": [], "menuItems": 0, "nodeMenuItems": 0, "cards": 0 }),
        }
    }

    pub fn entry_json(&self, id: &str) -> Value {
        let enabled = self.enabled.contains(id);
        let live = self.live_by_id(id);
        let mut v = Self::live_json(live);
        match self.installed.iter().find(|i| i.id == id) {
            Some(i) => {
                let (state, error) = match &i.manifest {
                    Err(e) => ("can't run".to_string(), e.clone()),
                    Ok(_) => self.state_text(id, enabled),
                };
                let m = i.manifest.as_ref().ok();
                v["id"] = json!(i.id);
                v["name"] = json!(i.name());
                v["description"] = json!(m.map(|m| m.description.as_str()).unwrap_or(""));
                v["version"] = json!(m.map(|m| m.version.as_str()).unwrap_or(""));
                v["control"] = json!(m.is_some_and(|m| m.can_control()));
                v["author"] = json!(m.map(|m| m.author.as_str()).unwrap_or(""));
                v["homepage"] = json!(m.map(|m| m.homepage.as_str()).unwrap_or(""));
                v["missing"] = json!(m.map(|m| market::missing_programs(&m.requires)).unwrap_or_default());
                v["update"] = json!(self.catalog.update_for(i));
                v["held"] = json!(self.catalog.held_update(i).unwrap_or_default());
                v["dir"] = json!(i.dir.to_string_lossy());
                v["installed"] = json!(true);
                v["enabled"] = json!(enabled);
                v["state"] = json!(state);
                v["error"] = json!(error);
            }
            None => {
                let l = live.cloned();
                v["id"] = json!(id);
                v["name"] = json!(l.as_ref().map(|l| l.name.as_str()).unwrap_or(id));
                v["description"] = json!("");
                v["version"] = json!("");
                v["control"] = json!(l.as_ref().is_some_and(|l| l.control));
                v["dir"] = json!("");
                v["installed"] = json!(false);
                v["enabled"] = json!(false);
                v["state"] = json!("running outside ZestBay");
                v["error"] = json!("");
            }
        }
        v
    }

    pub fn list_json(&self) -> Value {
        let mut ids: Vec<&str> = self.installed.iter().map(|i| i.id.as_str()).collect();
        for l in &self.live {
            if !ids.contains(&l.id.as_str()) {
                ids.push(&l.id);
            }
        }
        json!(ids.iter().map(|id| self.entry_json(id)).collect::<Vec<_>>())
    }

    pub fn cards(&self) -> Vec<(String, Card)> {
        self.live.iter().flat_map(|l| l.cards.iter().map(|c| (l.id.clone(), c.clone()))).collect()
    }

    pub fn tray_menus(&self) -> Vec<TrayMenu> {
        self.live
            .iter()
            .filter(|l| !l.menu.is_empty())
            .map(|l| TrayMenu { ext: l.id.clone(), title: l.name.clone(), inline: l.inline, items: l.menu.clone() })
            .collect()
    }

    pub fn node_menu_json(&self) -> Value {
        let rows: Vec<Value> = self
            .live
            .iter()
            .flat_map(|l| {
                l.node_menu.iter().map(move |item| {
                    let kinds: Vec<&str> = if item.nodes.is_empty() {
                        [NodeKind::Plugin, NodeKind::Subgraph, NodeKind::Virtual, NodeKind::Device, NodeKind::App]
                            .iter()
                            .map(|k| k.as_str())
                            .collect()
                    } else {
                        item.nodes.iter().map(|k| k.as_str()).collect()
                    };
                    json!({ "ext": l.id, "extName": l.name, "id": item.id, "label": item.label, "nodes": kinds })
                })
            })
            .collect();
        json!(rows)
    }
}

impl Drop for Extensions {
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root_with(manifests: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("zestbay-exts-{}", uuid::Uuid::new_v4()));
        for (id, json) in manifests {
            let dir = extensions_dir(&root).join(id);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(manifest::MANIFEST_FILE), json).unwrap();
        }
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    #[test]
    fn hello_uses_the_manifest_and_refuses_a_second_connection() {
        let root = root_with(&[
            ("reader", r#"{"name":"Reader","command":["x"]}"#),
            ("writer", r#"{"name":"Writer","command":["x"],"permissions":["control"]}"#),
        ]);
        let mut ext = Extensions::load(&root);
        let live = ext.hello(1, "reader", 1).unwrap();
        assert_eq!(live.name, "Reader");
        assert!(!live.control && live.managed);
        assert!(ext.hello(1, "reader", 1).is_ok());
        assert!(ext.hello(2, "reader", 0).unwrap_err().contains("already connected"));
        assert_eq!(ext.live.len(), 1);
        assert!(ext.hello(1, "writer", 1).is_err());
        assert!(ext.hello(3, "writer", zestbay_ctl::ext::PROTOCOL + 1).is_err());
        assert!(ext.hello(3, "bad id", 1).is_err());
        let dev = ext.hello(4, "devtool", 1).unwrap();
        assert!(dev.control && !dev.managed);
        assert!(ext.closed(1));
        assert!(!ext.closed(1));
        assert!(ext.live_by_id("reader").is_none());
        assert_eq!(ext.hello(2, "reader", 1).unwrap().conn, 2);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolve_by_id_or_name_and_enable_only_runnable_ones() {
        let root = root_with(&[
            ("chains", r#"{"name":"Chain switcher","command":["x"]}"#),
            ("broken", r#"{"name":"Broken","command":[]}"#),
        ]);
        let mut ext = Extensions::load(&root);
        assert_eq!(ext.resolve("chains").unwrap(), "chains");
        assert_eq!(ext.resolve("chain SWITCHER").unwrap(), "chains");
        assert!(ext.resolve("nope").is_err());
        assert!(ext.set_enabled("broken", true).is_err());
        assert!(ext.set_enabled("ghost", true).is_err());
        assert_eq!(ext.set_enabled("chains", true), Ok(true));
        assert_eq!(ext.set_enabled("chains", false), Ok(true));
        assert_eq!(ext.set_enabled("chains", false), Ok(false));
        assert!(ext.restart("chains").is_err());
        let list = ext.list_json();
        assert_eq!(list.as_array().unwrap().len(), 2);
        assert_eq!(list[0]["id"], "broken");
        assert_eq!(list[0]["state"], "can't run");
        assert_eq!(list[1]["state"], "off");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn contributions_show_up_for_the_tray_and_node_menus() {
        let root = root_with(&[]);
        let mut ext = Extensions::load(&root);
        ext.hello(7, "dev", 1).unwrap();
        assert!(ext.tray_menus().is_empty());
        let live = ext.live_by_conn_mut(7).unwrap();
        live.menu = vec![MenuItem { id: "a".into(), label: "A".into(), ..MenuItem::default() }];
        live.node_menu = vec![
            NodeMenuItem { id: "n".into(), label: "N".into(), nodes: vec![NodeKind::Subgraph] },
            NodeMenuItem { id: "all".into(), label: "All".into(), nodes: Vec::new() },
        ];
        let menus = ext.tray_menus();
        assert_eq!(menus.len(), 1);
        assert_eq!(menus[0].title, "dev");
        let nodes = ext.node_menu_json();
        assert_eq!(nodes[0]["nodes"], json!(["subgraph"]));
        assert_eq!(nodes[1]["nodes"].as_array().unwrap().len(), 5);
        let card = Card { subgraph: Some("sg".into()), ..Card::default() };
        ext.live_by_conn_mut(7).unwrap().cards = vec![card.clone()];
        assert_eq!(ext.cards(), [("dev".to_string(), card)]);
        let entry = ext.entry_json("dev");
        assert_eq!(entry["cards"], 1);
        assert_eq!(entry["state"], "running outside ZestBay");
        assert_eq!(entry["menuItems"], 1);
        std::fs::remove_dir_all(root).unwrap();
    }
}
