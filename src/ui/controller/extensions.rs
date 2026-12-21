use super::*;
use crate::control::ConnId;
use serde_json::{Value, json};

impl AppController {
    pub(super) fn start_extensions(mut self: Pin<&mut Self>) {
        let ext = crate::extensions::Extensions::load(&crate::session::root_dir());
        if !ext.installed.is_empty() {
            log::info!("Extensions: {} installed in {}", ext.installed.len(), ext.dir().display());
        }
        self.as_mut().rust_mut().extensions = Some(ext);
        self.as_mut().supervise_extensions();
    }

    pub(super) fn stop_extensions(mut self: Pin<&mut Self>) {
        if let Some(ext) = self.as_mut().rust_mut().extensions.as_mut() {
            ext.stop_all();
        }
    }

    pub(super) fn supervise_extensions(mut self: Pin<&mut Self>) {
        self.as_mut().poll_extension_catalog();
        let Some(socket) = self.rust().control.as_ref().map(|c| c.path().to_path_buf()) else {
            return;
        };
        let now = std::time::Instant::now();
        let changed = match self.as_mut().rust_mut().extensions.as_mut() {
            Some(ext) => ext.supervise(&socket, now),
            None => false,
        };
        if changed {
            self.as_mut().extensions_changed();
        }
    }

    pub(super) fn extension_connections_closed(mut self: Pin<&mut Self>, closed: Vec<ConnId>) {
        if closed.is_empty() {
            return;
        }
        let mut any = false;
        if let Some(ext) = self.as_mut().rust_mut().extensions.as_mut() {
            for conn in closed {
                if let Some(live) = ext.live_by_conn(conn) {
                    log::info!("Extension {}: disconnected", live.id);
                }
                any |= ext.closed(conn);
            }
        }
        if any {
            self.as_mut().extension_contributions_changed();
        }
    }

    pub(super) fn read_only_extension(&self, conn: ConnId) -> Option<String> {
        self.rust()
            .extensions
            .as_ref()?
            .live_by_conn(conn)
            .filter(|l| !l.control)
            .map(|l| l.name.clone())
    }

    pub(super) fn extension_contributions_changed(mut self: Pin<&mut Self>) {
        let menus = self.rust().extensions.as_ref().map(|e| e.tray_menus()).unwrap_or_default();
        if let Some(tray) = self.rust().tray_state.as_ref() {
            tray.set_extension_menus(menus);
        }
        self.as_mut().extensions_changed();
    }

    fn send_extension_event(&self, id: &str, event: Value) -> Result<String, String> {
        let ext = self.rust().extensions.as_ref().ok_or("ZestBay is still starting up.")?;
        let live = ext.live_by_id(id).ok_or_else(|| format!("{id} is not running."))?;
        let server = self.rust().control.as_ref().ok_or("The control socket is not open.")?;
        if server.send_to(live.conn, &event) {
            Ok(live.name.clone())
        } else {
            Err(format!("Could not reach {}.", live.name))
        }
    }

    pub(super) fn extension_tray_clicked(&self, ext: &str, item: &str, checked: Option<bool>) {
        let mut event = json!({ "event": "menu-item", "item": item });
        if let Some(c) = checked {
            event["checked"] = json!(c);
        }
        if let Err(e) = self.send_extension_event(ext, event) {
            log::warn!("Tray: {e}");
        }
    }

    pub(super) fn run_extension_action(&self, query: &str, action: &str) -> Result<(String, String), String> {
        let ext = self.rust().extensions.as_ref().ok_or("ZestBay is still starting up.")?;
        let id = ext.resolve(query)?;
        let Some(live) = ext.live_by_id(&id) else {
            let name = ext.installed.iter().find(|i| i.id == id).map(|i| i.name().to_string()).unwrap_or(id);
            return Err(format!("{name} is not running."));
        };
        if !live.actions.iter().any(|a| a.id == action) {
            let known: Vec<&str> = live.actions.iter().map(|a| a.id.as_str()).collect();
            return Err(if known.is_empty() {
                format!("{} has no actions.", live.name)
            } else {
                format!("{} has no action \"{action}\". Its actions: {}.", live.name, known.join(", "))
            });
        }
        let name = self.send_extension_event(&id, json!({ "event": "action", "action": action }))?;
        Ok((id, name))
    }

    fn save_enabled_extensions(&self) {
        if crate::session::read_only() {
            return;
        }
        if let Some(ext) = self.rust().extensions.as_ref()
            && let Err(e) = config::write_atomic(ext.enabled_path(), ext.enabled_json().as_bytes())
        {
            log::warn!("Could not save {}: {e}", ext.enabled_path().display());
        }
    }

    pub(super) fn switch_extension(mut self: Pin<&mut Self>, id: &str, on: bool) -> Result<Value, String> {
        let changed = {
            let mut rust = self.as_mut().rust_mut();
            let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
            ext.set_enabled(id, on)?
        };
        if changed {
            log::info!("Extension {id}: switched {}", if on { "on" } else { "off" });
            self.save_enabled_extensions();
        }
        self.as_mut().supervise_extensions();
        self.as_mut().extensions_changed();
        Ok(self.rust().extensions.as_ref().map(|e| e.entry_json(id)).unwrap_or(Value::Null))
    }

    pub(super) fn restart_extension_now(mut self: Pin<&mut Self>, id: &str) -> Result<Value, String> {
        let conn = {
            let mut rust = self.as_mut().rust_mut();
            let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
            ext.restart(id)?;
            ext.live_by_id(id).map(|l| l.conn)
        };
        if let (Some(conn), Some(server)) = (conn, self.rust().control.as_ref()) {
            server.disconnect(conn);
        }
        self.as_mut().supervise_extensions();
        self.as_mut().extensions_changed();
        Ok(self.rust().extensions.as_ref().map(|e| e.entry_json(id)).unwrap_or(Value::Null))
    }

    fn poll_extension_catalog(mut self: Pin<&mut Self>) {
        let (changed, finished) = match self.as_mut().rust_mut().extensions.as_mut() {
            Some(ext) => ext.catalog.poll(),
            None => return,
        };
        if let Some(done) = finished
            && done.ok
        {
            log::info!("Extension {}: installed from the extension list", done.id);
            if let Some(ext) = self.as_mut().rust_mut().extensions.as_mut() {
                ext.after_install(&done.id);
            }
        }
        if changed {
            self.as_mut().extensions_changed();
        }
    }

    pub(super) fn install_extension_from_catalog(mut self: Pin<&mut Self>, id: &str) -> Result<(), String> {
        {
            let mut rust = self.as_mut().rust_mut();
            let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
            let dir = ext.dir().to_path_buf();
            ext.catalog.install(id, &dir)?;
        }
        self.as_mut().extensions_changed();
        Ok(())
    }

    pub(super) fn uninstall_extension_now(mut self: Pin<&mut Self>, id: &str) -> Result<(), String> {
        let was_on = {
            let mut rust = self.as_mut().rust_mut();
            let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
            ext.uninstall(id)?
        };
        log::info!("Extension {id}: uninstalled");
        if was_on {
            self.save_enabled_extensions();
        }
        self.as_mut().extension_contributions_changed();
        Ok(())
    }

    pub fn extension_catalog_json(mut self: Pin<&mut Self>, query: String) -> String {
        let q = query.to_string();
        let mut rust = self.as_mut().rust_mut();
        let Some(ext) = rust.extensions.as_mut() else {
            return String::from("{}");
        };
        ext.rescan();
        String::from(&ext.catalog_json(Some(&q)).to_string())
    }

    pub fn refresh_extension_catalog(mut self: Pin<&mut Self>, force: bool) {
        if let Some(ext) = self.as_mut().rust_mut().extensions.as_mut() {
            ext.catalog.refresh(force);
        }
        self.as_mut().extensions_changed();
    }

    pub fn install_extension(self: Pin<&mut Self>, id: String) -> String {
        match self.install_extension_from_catalog(&id.to_string()) {
            Ok(()) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn uninstall_extension(self: Pin<&mut Self>, id: String) -> String {
        match self.uninstall_extension_now(&id.to_string()) {
            Ok(()) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn get_extensions_json(mut self: Pin<&mut Self>) -> String {
        let mut rust = self.as_mut().rust_mut();
        let Some(ext) = rust.extensions.as_mut() else {
            return String::from("[]");
        };
        ext.rescan();
        String::from(&ext.list_json().to_string())
    }

    pub fn set_extension_enabled(self: Pin<&mut Self>, id: String, enabled: bool) -> String {
        match self.switch_extension(&id.to_string(), enabled) {
            Ok(_) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn restart_extension(self: Pin<&mut Self>, id: String) -> String {
        match self.restart_extension_now(&id.to_string()) {
            Ok(_) => String::from(""),
            Err(e) => String::from(&e),
        }
    }

    pub fn extensions_folder(self: Pin<&mut Self>) -> String {
        let dir = match self.rust().extensions.as_ref() {
            Some(ext) => ext.dir().to_path_buf(),
            None => crate::extensions::extensions_dir(&crate::session::root_dir()),
        };
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::warn!("Could not create {}: {e}", dir.display());
        }
        String::from(&dir.to_string_lossy().to_string())
    }

    pub fn extension_node_menu_json(self: Pin<&mut Self>) -> String {
        let rows = self.rust().extensions.as_ref().map(|e| e.node_menu_json()).unwrap_or_else(|| json!([]));
        String::from(&rows.to_string())
    }

    pub fn extension_cards(&self) -> Vec<(String, zestbay_ctl::Card)> {
        self.rust().extensions.as_ref().map(|e| e.cards()).unwrap_or_default()
    }

    pub fn run_extension_node_item(self: Pin<&mut Self>, ext: String, item: String, node_json: String) {
        self.tell_extension_about_node("node-menu-item", ext, item, node_json);
    }

    pub fn run_extension_card_item(self: Pin<&mut Self>, ext: String, item: String, node_json: String) {
        self.tell_extension_about_node("card-item", ext, item, node_json);
    }

    fn tell_extension_about_node(mut self: Pin<&mut Self>, what: &str, ext: String, item: String, node_json: String) {
        let node: Value = serde_json::from_str(&node_json).unwrap_or(Value::Null);
        let mut event = self.as_mut().extension_node_payload(&node);
        event["event"] = json!(what);
        event["item"] = json!(item);
        event["kind"] = node["kind"].clone();
        if let Err(e) = self.send_extension_event(&ext, event) {
            log::warn!("Node: {e}");
            self.as_mut().notice(e);
        }
    }
}
