use super::*;
use crate::tray::VolumeEntry;
use crate::tray_icon::IconStyle;
use crate::volume::{self as vol, MuteMode, PluginVolume, Scale, TrayIcon, VolumeConfig};

pub(super) struct PluginVolumeState {
    pub instance_id: u64,
    pub mapping: PluginVolume,
    pub param: crate::plugin::ParameterValue,
}

const PENDING_FOR: Duration = Duration::from_millis(600);

impl qobject::AppController {
    pub(super) fn load_volumes(mut self: Pin<&mut Self>) {
        let config = load_config::<VolumeConfig>(vol::FILE).ok().flatten().unwrap_or_default();
        log::info!(
            "Volume control: {} plugin volume(s), master {}, {} tray icon(s)",
            config.plugins.len(),
            config.master.as_deref().unwrap_or("none"),
            config.tray.len()
        );
        let mut rust = self.as_mut().rust_mut();
        rust.volumes = config;
        rust.volume_pending.clear();
    }

    pub(super) fn persist_volumes(&self) {
        let config = &self.rust().volumes;
        let json = serde_json::to_string_pretty(config).unwrap_or_default();
        write_config(vol::FILE, json.as_bytes(), config.is_empty());
    }

    pub(super) fn volume_key(&self, n: &Node) -> String {
        if n.node_type == Some(NodeType::Plugin)
            && let Some(mgr) = self.rust().plugin_manager.as_ref()
            && let Some(info) = mgr.active_instances().values().find(|i| i.pw_node_id == Some(n.id))
        {
            return format!("plugin:{}", info.stable_id);
        }
        layout_key(n, self.rust().plugin_manager.as_ref())
    }

    pub(super) fn volume_name(&self, n: &Node) -> String {
        if n.node_type == Some(NodeType::Plugin)
            && let Some(mgr) = self.rust().plugin_manager.as_ref()
            && let Some(info) = mgr.active_instances().values().find(|i| i.pw_node_id == Some(n.id))
        {
            return info.display_name.clone();
        }
        n.display_name().to_string()
    }

    pub(super) fn plugin_volume(&self, node_id: u32) -> Option<PluginVolumeState> {
        let mgr = self.rust().plugin_manager.as_ref()?;
        let (id, info) = mgr.active_instances().iter().find(|(_, i)| i.pw_node_id == Some(node_id))?;
        let mut mapping = self.rust().volumes.plugin(&info.stable_id)?.clone();
        let param = mapping.find_param(&info.parameters)?.clone();
        mapping.scale = mapping.scale.fit(&param);
        Some(PluginVolumeState {
            instance_id: *id,
            mapping,
            param,
        })
    }

    pub(super) fn is_volume_param(&self, instance_id: u64, port_index: usize) -> bool {
        let Some(info) = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(instance_id))
        else {
            return false;
        };
        self.rust()
            .volumes
            .plugin(&info.stable_id)
            .and_then(|m| m.find_param(&info.parameters))
            .is_some_and(|p| p.port_index == port_index)
    }

    pub(super) fn volume_state(&self, n: &Node) -> Option<(f64, bool)> {
        if let Some(s) = self.plugin_volume(n.id) {
            let mut shown = s.param.clone();
            if s.mapping.muted
                && let Some(restore) = s.mapping.restore
            {
                shown.value = restore;
            }
            return Some((s.mapping.level(&shown), s.mapping.muted));
        }
        let v = n.volume.as_ref()?;
        let mut level = v.level() as f64;
        let mut muted = v.mute;
        if let Some(&(l, m, at)) = self.rust().volume_pending.get(&n.id)
            && at.elapsed() < PENDING_FOR
        {
            level = l.unwrap_or(level);
            muted = m.unwrap_or(muted);
        }
        Some((level, muted))
    }

    fn note_pending(mut self: Pin<&mut Self>, node_id: u32, level: Option<f64>, muted: Option<bool>) {
        let pending = &mut self.as_mut().rust_mut().volume_pending;
        pending.retain(|_, (_, _, at)| at.elapsed() < PENDING_FOR);
        let entry = pending.entry(node_id).or_insert((None, None, Instant::now()));
        if level.is_some() {
            entry.0 = level;
        }
        if muted.is_some() {
            entry.1 = muted;
        }
        entry.2 = Instant::now();
    }

    fn apply_plugin_param(mut self: Pin<&mut Self>, instance_id: u64, port_index: usize, value: f32) {
        self.as_mut().set_instance_parameter(instance_id, port_index, value);
        self.as_mut()
            .plugin_parameter_changed(instance_id, port_index as u32, value);
    }

    pub(super) fn set_plugin_level(mut self: Pin<&mut Self>, node_id: u32, level: f64) -> bool {
        let Some(s) = self.plugin_volume(node_id) else {
            return false;
        };
        let value = s.mapping.value(&s.param, level);
        if s.mapping.muted && s.mapping.restore.is_some() {
            if let Some(m) = self.as_mut().rust_mut().volumes.plugin_mut(&s.mapping.stable_id) {
                m.restore = Some(value);
            }
            self.persist_volumes();
        } else {
            self.as_mut().apply_plugin_param(s.instance_id, s.param.port_index, value);
        }
        true
    }

    pub(super) fn set_plugin_muted(mut self: Pin<&mut Self>, node_id: u32, muted: bool) -> bool {
        let Some(s) = self.plugin_volume(node_id) else {
            return false;
        };
        if s.mapping.muted == muted {
            return true;
        }
        let Some(info) = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(s.instance_id))
            .cloned()
        else {
            return false;
        };
        let mut next = s.mapping.clone();
        next.muted = muted;
        let mut params: Vec<(usize, f32)> = Vec::new();
        let mut enabled = None;
        if muted {
            if s.mapping.mute.lowers() {
                next.restore = Some(s.param.value);
                params.push((s.param.port_index, s.mapping.silent(&s.param)));
            }
            if s.mapping.mute.turns_off() {
                next.enabled_restore = Some(info.enabled);
                enabled = Some(false);
            }
            if let Some(sw) = s.mapping.find_switch(&info.parameters) {
                next.switch_restore = Some(sw.value);
                params.push((sw.port_index, vol::flipped(sw)));
            }
        } else {
            if let Some(value) = next.restore.take() {
                params.push((s.param.port_index, value));
            }
            if let Some(on) = next.enabled_restore.take() {
                enabled = Some(on);
            }
            if let Some(value) = next.switch_restore.take()
                && let Some(sw) = s.mapping.find_switch(&info.parameters)
            {
                params.push((sw.port_index, value));
            }
        }
        next.scale = self
            .rust()
            .volumes
            .plugin(&s.mapping.stable_id)
            .map(|m| m.scale)
            .unwrap_or(next.scale);
        if let Some(m) = self.as_mut().rust_mut().volumes.plugin_mut(&s.mapping.stable_id) {
            *m = next;
        }
        self.persist_volumes();
        for (port, value) in params {
            self.as_mut().apply_plugin_param(s.instance_id, port, value);
        }
        if let Some(on) = enabled {
            self.as_mut().set_instance_enabled(s.instance_id, on);
        }
        true
    }

    pub(super) fn set_plugin_volume_ceiling(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        ceiling: Option<f32>,
    ) -> Result<(), String> {
        let (stable_id, param, scale) = self.mapped_volume(instance_id)?;
        if let Some(c) = ceiling {
            vol::check_ceiling(&param, scale, c)?;
        }
        let mapping = {
            let mut rust = self.as_mut().rust_mut();
            let Some(m) = rust.volumes.plugin_mut(&stable_id) else {
                return Err("This plugin has no volume parameter yet".into());
            };
            m.ceiling = ceiling;
            m.clone()
        };
        let top = vol::top_value(&param, scale, ceiling) as f32;
        let over = if param.min <= param.max { param.value > top } else { param.value < top };
        if mapping.muted {
            if let Some(r) = mapping.restore
                && ((param.min <= param.max && r > top) || (param.min > param.max && r < top))
                && let Some(m) = self.as_mut().rust_mut().volumes.plugin_mut(&stable_id)
            {
                m.restore = Some(top);
            }
        } else if over {
            self.as_mut().apply_plugin_param(instance_id, param.port_index, top);
        }
        self.persist_volumes();
        self.as_mut().graph_changed();
        Ok(())
    }

    pub(super) fn set_plugin_volume_mute(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        mode: Option<MuteMode>,
        switch: Option<Option<String>>,
    ) -> Result<(), String> {
        let (stable_id, _, _) = self.mapped_volume(instance_id)?;
        if let Some(Some(symbol)) = switch.as_ref() {
            let info = self
                .rust()
                .plugin_manager
                .as_ref()
                .and_then(|m| m.get_instance(instance_id))
                .ok_or_else(|| "That plugin is gone.".to_string())?;
            let p = info
                .parameters
                .iter()
                .find(|p| &p.symbol == symbol)
                .ok_or_else(|| format!("{} has no parameter \"{symbol}\"", info.display_name))?;
            if !p.is_toggle {
                return Err(format!("{} is not an on/off switch", if p.name.is_empty() { &p.symbol } else { &p.name }));
            }
        }
        let was_muted = self.rust().volumes.plugin(&stable_id).is_some_and(|m| m.muted);
        let node_id = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(instance_id))
            .and_then(|i| i.pw_node_id);
        if was_muted && let Some(id) = node_id {
            self.as_mut().set_plugin_muted(id, false);
        }
        if let Some(m) = self.as_mut().rust_mut().volumes.plugin_mut(&stable_id) {
            if let Some(mode) = mode {
                m.mute = mode;
            }
            if let Some(sw) = switch {
                m.mute_switch = sw;
            }
        }
        if was_muted && let Some(id) = node_id {
            self.as_mut().set_plugin_muted(id, true);
        }
        self.persist_volumes();
        self.as_mut().graph_changed();
        Ok(())
    }

    fn mapped_volume(&self, instance_id: u64) -> Result<(String, crate::plugin::ParameterValue, Scale), String> {
        let info = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(instance_id))
            .ok_or_else(|| "That plugin is gone.".to_string())?;
        let m = self
            .rust()
            .volumes
            .plugin(&info.stable_id)
            .ok_or_else(|| format!("{} has no volume parameter yet; pick one first", info.display_name))?;
        let p = m
            .find_param(&info.parameters)
            .ok_or_else(|| format!("{} no longer has its volume parameter", info.display_name))?;
        Ok((info.stable_id.clone(), p.clone(), m.scale.fit(p)))
    }

    pub(super) fn set_target_level(mut self: Pin<&mut Self>, node_id: u32, level: f64) {
        let level = level.clamp(0.0, 1.0);
        if self.as_mut().set_plugin_level(node_id, level) {
            self.as_mut().graph_changed();
            return;
        }
        self.as_mut().note_pending(node_id, Some(level), None);
        if let Some(ref tx) = self.rust().cmd_tx {
            let _ = tx.send(PwCommand::SetNodeVolume {
                node_id,
                volume: level as f32,
            });
        }
    }

    pub(super) fn set_target_muted(mut self: Pin<&mut Self>, node_id: u32, muted: bool) {
        if self.as_mut().set_plugin_muted(node_id, muted) {
            self.as_mut().graph_changed();
            return;
        }
        self.as_mut().note_pending(node_id, None, Some(muted));
        if let Some(ref tx) = self.rust().cmd_tx {
            let _ = tx.send(PwCommand::SetNodeMute { node_id, mute: muted });
        }
    }

    fn ready_nodes(&self) -> Vec<Node> {
        self.rust()
            .graph
            .as_ref()
            .map(|g| g.get_all_nodes().into_iter().filter(|n| n.ready).collect())
            .unwrap_or_default()
    }

    pub(super) fn node_by_volume_key(&self, key: &str) -> Option<Node> {
        self.ready_nodes().into_iter().find(|n| self.volume_key(n) == key)
    }

    fn fallback_master(&self, nodes: &[Node]) -> Option<Node> {
        let key = match self.rust().default_node_key.clone() {
            Some(k) => k,
            None => std::fs::read_to_string(config_path("default_node.txt"))
                .map(|s| s.trim().to_string())
                .unwrap_or_default(),
        };
        if key.is_empty() {
            return None;
        }
        let mgr = self.rust().plugin_manager.as_ref();
        nodes
            .iter()
            .find(|n| layout_key(n, mgr) == key && self.volume_state(n).is_some())
            .cloned()
    }

    pub(super) fn master_node_in(&self, nodes: &[Node]) -> Option<Node> {
        match self.rust().volumes.master.as_deref() {
            Some(key) => nodes
                .iter()
                .find(|n| self.volume_key(n) == key && self.volume_state(n).is_some())
                .cloned(),
            None => self.fallback_master(nodes),
        }
    }

    pub(super) fn master_node(&self) -> Option<Node> {
        self.master_node_in(&self.ready_nodes())
    }

    pub(super) fn step_volume(mut self: Pin<&mut Self>, node: &Node, steps: i32) -> Option<f64> {
        let (level, _) = self.volume_state(node)?;
        let range = self.plugin_volume(node.id).is_some_and(|s| s.mapping.scale == Scale::Range);
        let prefs = &self.rust().prefs;
        let next = if prefs.volume_in_db && !range {
            vol::step_db(level, steps, prefs.volume_step_db, self.volume_db_offset(node))
        } else {
            vol::step(level, steps, prefs.volume_step_percent)
        };
        self.as_mut().set_target_level(node.id, next);
        Some(next)
    }

    pub(super) fn toggle_volume_mute(mut self: Pin<&mut Self>, node: &Node) -> Option<bool> {
        let (_, muted) = self.volume_state(node)?;
        self.as_mut().set_target_muted(node.id, !muted);
        Some(!muted)
    }

    pub(super) fn show_volume_osd(&self, n: &Node) {
        if let Some(entry) = self.volume_entry(n, self.volume_key(n)) {
            crate::osd::show(entry);
        }
    }

    pub(super) fn step_master(mut self: Pin<&mut Self>, steps: i32) {
        match self.master_node() {
            Some(n) => {
                self.as_mut().step_volume(&n, steps);
                self.show_volume_osd(&n);
            }
            None => log::info!("Master volume step ignored: no master volume node"),
        }
    }

    pub(super) fn toggle_master_mute(mut self: Pin<&mut Self>) {
        match self.master_node() {
            Some(n) => {
                self.as_mut().toggle_volume_mute(&n);
                self.show_volume_osd(&n);
            }
            None => log::info!("Master mute ignored: no master volume node"),
        }
    }

    pub(super) fn set_master_key(mut self: Pin<&mut Self>, key: Option<String>) {
        self.as_mut().rust_mut().volumes.master = key;
        self.persist_volumes();
        self.as_mut().graph_changed();
    }

    pub(super) fn update_tray_icon(mut self: Pin<&mut Self>, key: &str, edit: impl FnOnce(&mut TrayIcon)) {
        let mut icon = self.rust().volumes.icon(key);
        edit(&mut icon);
        if self.rust().volumes.icon(key) == icon {
            return;
        }
        self.as_mut().rust_mut().volumes.set_icon(key, icon);
        self.persist_volumes();
        self.as_mut().graph_changed();
        self.as_mut().sync_volume_tray();
    }

    pub(super) fn tray_look(&self, n: &Node, key: &str) -> crate::tray_icon::Look {
        let capture = matches!(n.node_type, Some(NodeType::Source) | Some(NodeType::StreamInput));
        self.rust().volumes.icon(key).look(&self.volume_name(n), capture)
    }

    pub(super) fn set_tray_key(mut self: Pin<&mut Self>, key: &str, on: bool) {
        let tray = &mut self.as_mut().rust_mut().volumes.tray;
        tray.retain(|k| k != key);
        if on {
            tray.push(key.to_string());
        }
        self.persist_volumes();
        self.as_mut().graph_changed();
    }

    pub(super) fn map_plugin_volume(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        port_index: Option<usize>,
        scale: Option<Scale>,
    ) -> Result<Option<PluginVolume>, String> {
        let info = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(instance_id))
            .cloned()
            .ok_or_else(|| "That plugin is gone.".to_string())?;
        let previous = self.rust().volumes.plugin(&info.stable_id).cloned();
        if let Some(prev) = previous.as_ref()
            && prev.muted
            && let Some(restore) = prev.restore
            && let Some(p) = prev.find_param(&info.parameters)
            && port_index != Some(p.port_index)
        {
            self.as_mut().apply_plugin_param(instance_id, p.port_index, restore);
        }
        let Some(port_index) = port_index else {
            self.as_mut()
                .rust_mut()
                .volumes
                .plugins
                .retain(|p| p.stable_id != info.stable_id);
            self.persist_volumes();
            self.as_mut().graph_changed();
            return Ok(None);
        };
        let param = info
            .parameters
            .iter()
            .find(|p| p.port_index == port_index)
            .cloned()
            .ok_or_else(|| format!("{} has no parameter {port_index}", info.display_name))?;
        if param.is_toggle {
            return Err(format!("{} is an on/off switch, not a level", param.name));
        }
        let same_param = previous.as_ref().is_some_and(|p| p.port_index == port_index);
        let mapping = PluginVolume {
            stable_id: info.stable_id.clone(),
            port_index,
            symbol: param.symbol.clone(),
            scale: scale
                .or_else(|| previous.as_ref().filter(|_| same_param).map(|p| p.scale))
                .unwrap_or_else(|| Scale::guess(&param))
                .fit(&param),
            muted: same_param && previous.as_ref().is_some_and(|p| p.muted),
            restore: if same_param { previous.as_ref().and_then(|p| p.restore) } else { None },
            ceiling: if same_param { previous.as_ref().and_then(|p| p.ceiling) } else { None },
            mute: previous.as_ref().map(|p| p.mute).unwrap_or_default(),
            mute_switch: previous.as_ref().and_then(|p| p.mute_switch.clone()),
            switch_restore: if same_param { previous.as_ref().and_then(|p| p.switch_restore) } else { None },
            enabled_restore: if same_param { previous.as_ref().and_then(|p| p.enabled_restore) } else { None },
        };
        let volumes = &mut self.as_mut().rust_mut().volumes;
        volumes.plugins.retain(|p| p.stable_id != info.stable_id);
        volumes.plugins.push(mapping.clone());
        self.persist_volumes();
        self.as_mut().graph_changed();
        Ok(Some(mapping))
    }

    pub(super) fn decorate_volume(&self, n: &Node, val: &mut serde_json::Value) {
        let key = self.volume_key(n);
        if let Some(s) = self.plugin_volume(n.id) {
            if let Some((level, muted)) = self.volume_state(n) {
                val["volume"] = serde_json::json!(level);
                val["muted"] = serde_json::json!(muted);
            }
            val["volumeParam"] = serde_json::json!(if s.param.name.is_empty() { &s.param.symbol } else { &s.param.name });
            val["volumeScale"] = serde_json::json!(s.mapping.scale.as_str());
            if let Some(offset) = s.mapping.db_offset(&s.param) {
                val["volumeDbOffset"] = serde_json::json!(offset);
            }
        } else if let Some((level, muted)) = self.volume_state(n) {
            val["volume"] = serde_json::json!(level);
            val["muted"] = serde_json::json!(muted);
        }
        val["volumeKey"] = serde_json::json!(key);
        if self.rust().volumes.in_tray(&key) {
            let icon = self.rust().volumes.icon(&key);
            let look = self.tray_look(n, &key);
            val["trayVolume"] = serde_json::json!(true);
            val["trayStyle"] = serde_json::json!(look.style.as_str());
            val["trayStyleSet"] = serde_json::json!(icon.style.is_some());
            val["trayColor"] = serde_json::json!(look.color);
            val["trayColorHex"] = serde_json::json!(crate::tray_icon::hex(&look.color));
            val["trayLetter"] = serde_json::json!(icon.letter.unwrap_or_default());
        }
        if self.rust().volumes.is_master(&key) {
            val["masterVolume"] = serde_json::json!(true);
        }
    }

    fn volume_entry(&self, n: &Node, key: String) -> Option<VolumeEntry> {
        let (level, muted) = self.volume_state(n)?;
        let range = self.plugin_volume(n.id).is_some_and(|s| s.mapping.scale == Scale::Range);
        let look = self.tray_look(n, &key);
        Some(VolumeEntry {
            key,
            name: self.volume_name(n),
            level,
            muted,
            db: self.rust().prefs.volume_in_db && !range,
            db_offset: self.volume_db_offset(n),
            look,
        })
    }

    pub(super) fn volume_db_offset(&self, n: &Node) -> f64 {
        self.plugin_volume(n.id).and_then(|s| s.mapping.db_offset(&s.param)).unwrap_or(0.0)
    }

    pub(super) fn sync_volume_tray(self: Pin<&mut Self>) {
        let Some(tray) = self.rust().tray_state.clone() else {
            return;
        };
        let nodes = &self.rust().cached_nodes;
        let ready: Vec<Node> = nodes.iter().filter(|n| n.ready).cloned().collect();
        let master = self
            .master_node_in(&ready)
            .and_then(|n| self.volume_entry(&n, self.volume_key(&n)));
        let icons: Vec<VolumeEntry> = self
            .rust()
            .volumes
            .tray
            .iter()
            .filter_map(|key| {
                let n = ready.iter().find(|n| self.volume_key(n) == *key)?;
                self.volume_entry(n, key.clone())
            })
            .collect();
        tray.set_master(master);
        tray.set_volume_icons(icons);
    }

    pub(super) fn handle_volume_tray_action(mut self: Pin<&mut Self>, action: crate::tray::TrayAction) {
        use crate::tray::TrayAction;
        match action {
            TrayAction::MasterStep(steps) => self.as_mut().step_master(steps),
            TrayAction::MasterMute => self.as_mut().toggle_master_mute(),
            TrayAction::NodeStep(key, steps) => {
                if let Some(n) = self.node_by_volume_key(&key) {
                    self.as_mut().step_volume(&n, steps);
                    self.show_volume_osd(&n);
                }
            }
            TrayAction::NodeMute(key) => {
                if let Some(n) = self.node_by_volume_key(&key) {
                    self.as_mut().toggle_volume_mute(&n);
                    self.show_volume_osd(&n);
                }
            }
            TrayAction::RemoveFromTray(key) => self.as_mut().set_tray_key(&key, false),
            TrayAction::IconStyle(key, style) => self.as_mut().update_tray_icon(&key, |i| i.style = Some(style)),
            TrayAction::IconColor(key, color) => {
                let color = (color != crate::tray_icon::ZEST).then_some(color);
                self.as_mut().update_tray_icon(&key, |i| i.color = color)
            }
            TrayAction::IconLetter(key, on) => {
                self.as_mut()
                    .update_tray_icon(&key, |i| i.letter = on.then(|| vol::AUTO_LETTER.to_string()))
            }
            _ => {}
        }
    }

    pub(super) fn restart_shortcuts(mut self: Pin<&mut Self>) {
        let want = self.rust().prefs.volume_shortcuts;
        let running = self.rust().shortcuts.is_some();
        if want && !running {
            self.as_mut().rust_mut().shortcuts = Some(crate::shortcuts::Shortcuts::start());
        } else if !want && running {
            self.as_mut().rust_mut().shortcuts = None;
        }
    }

    pub(super) fn poll_shortcuts(mut self: Pin<&mut Self>) {
        let actions = match self.rust().shortcuts.as_ref() {
            Some(s) => s.take(),
            None => return,
        };
        for action in actions {
            use crate::shortcuts::ShortcutAction;
            match action {
                ShortcutAction::VolumeUp => self.as_mut().step_master(1),
                ShortcutAction::VolumeDown => self.as_mut().step_master(-1),
                ShortcutAction::Mute => self.as_mut().toggle_master_mute(),
            }
        }
    }
}

impl qobject::AppController {
    pub fn get_volume_info_json(self: Pin<&mut Self>, node_id: u32) -> QString {
        let Some(n) = self.rust().graph.as_ref().and_then(|g| g.get_node(node_id)) else {
            return QString::from("{}");
        };
        let key = self.volume_key(&n);
        let state = self.volume_state(&n);
        let mut v = serde_json::json!({
            "key": key,
            "name": self.volume_name(&n),
            "hasVolume": state.is_some(),
            "level": state.map(|s| s.0),
            "muted": state.map(|s| s.1),
            "tray": self.rust().volumes.in_tray(&key),
            "master": self.rust().volumes.is_master(&key),
            "masterKey": self.rust().volumes.master,
        });
        if let Some(s) = self.plugin_volume(node_id) {
            v["param"] = serde_json::json!({
                "portIndex": s.param.port_index,
                "symbol": s.param.symbol,
                "name": s.param.name,
                "scale": s.mapping.scale.as_str(),
                "min": s.param.min,
                "max": s.param.max,
                "ceiling": s.mapping.ceiling,
                "top": vol::top_value(&s.param, s.mapping.scale, s.mapping.ceiling),
                "defaultTop": vol::top_value(&s.param, s.mapping.scale, None),
            });
            v["mute"] = serde_json::json!(s.mapping.mute.as_str());
            v["muteSwitch"] = serde_json::json!(s.mapping.mute_switch);
            let switches: Vec<serde_json::Value> = self
                .rust()
                .plugin_manager
                .as_ref()
                .and_then(|m| m.get_instance(s.instance_id))
                .map(|i| {
                    i.parameters
                        .iter()
                        .filter(|p| p.is_toggle)
                        .map(|p| serde_json::json!({ "symbol": p.symbol, "name": if p.name.is_empty() { &p.symbol } else { &p.name } }))
                        .collect()
                })
                .unwrap_or_default();
            v["switches"] = serde_json::json!(switches);
        }
        QString::from(&v.to_string())
    }

    pub fn set_volume_ceiling(mut self: Pin<&mut Self>, node_id: u32, value: QString) {
        let Some(instance_id) = self.find_instance_id_for_node(node_id) else {
            return;
        };
        let text = value.to_string();
        let text = text.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
        let ceiling = if text.is_empty() {
            None
        } else {
            match text.replace('\u{2212}', "-").parse::<f32>() {
                Ok(v) => Some(v),
                Err(_) => {
                    self.as_mut()
                        .error_occurred(QString::from(&format!("\"{}\" is not a number", value.to_string().trim())));
                    return;
                }
            }
        };
        if let Err(e) = self.as_mut().set_plugin_volume_ceiling(instance_id, ceiling) {
            self.as_mut().error_occurred(QString::from(&e));
        }
    }

    pub fn set_volume_mute(mut self: Pin<&mut Self>, node_id: u32, mode: QString, switch_symbol: QString) {
        let Some(instance_id) = self.find_instance_id_for_node(node_id) else {
            return;
        };
        let mode = MuteMode::parse(&mode.to_string());
        let symbol = switch_symbol.to_string();
        let switch = Some(if symbol.is_empty() { None } else { Some(symbol) });
        if let Err(e) = self.as_mut().set_plugin_volume_mute(instance_id, mode, switch) {
            self.as_mut().error_occurred(QString::from(&e));
        }
    }

    pub fn set_volume_param(mut self: Pin<&mut Self>, node_id: u32, port_index: i32, scale: QString) {
        let Some(instance_id) = self.find_instance_id_for_node(node_id) else {
            return;
        };
        let port = usize::try_from(port_index).ok();
        let scale = Scale::parse(&scale.to_string());
        if let Err(e) = self.as_mut().map_plugin_volume(instance_id, port, scale) {
            self.as_mut().error_occurred(QString::from(&e));
        }
    }

    pub fn guess_volume_scale(self: Pin<&mut Self>, node_id: u32, port_index: u32) -> QString {
        let scale = self
            .find_instance_id_for_node(node_id)
            .and_then(|id| self.rust().plugin_manager.as_ref()?.get_instance(id).cloned())
            .and_then(|info| info.parameters.into_iter().find(|p| p.port_index == port_index as usize))
            .map(|p| Scale::guess(&p))
            .unwrap_or_default();
        QString::from(scale.as_str())
    }

    pub fn set_tray_volume(mut self: Pin<&mut Self>, node_id: u32, on: bool) {
        let Some(n) = self.rust().graph.as_ref().and_then(|g| g.get_node(node_id)) else {
            return;
        };
        let key = self.volume_key(&n);
        self.as_mut().set_tray_key(&key, on);
    }

    pub fn tray_icon_options_json(self: Pin<&mut Self>) -> QString {
        let styles: Vec<serde_json::Value> = IconStyle::ALL
            .iter()
            .map(|s| serde_json::json!({ "key": s.as_str(), "label": s.label() }))
            .collect();
        let colors: Vec<serde_json::Value> = crate::tray_icon::COLORS
            .iter()
            .map(|(key, label, _)| serde_json::json!({ "key": key, "label": label, "hex": crate::tray_icon::hex(key) }))
            .collect();
        QString::from(&serde_json::json!({ "styles": styles, "colors": colors }).to_string())
    }

    fn tray_key_for(&self, node_id: u32) -> Option<String> {
        let n = self.rust().graph.as_ref()?.get_node(node_id)?;
        Some(self.volume_key(&n))
    }

    pub fn set_tray_icon_style(mut self: Pin<&mut Self>, node_id: u32, style: QString) {
        let Some(key) = self.tray_key_for(node_id) else { return };
        let style = IconStyle::parse(&style.to_string());
        self.as_mut().update_tray_icon(&key, |i| i.style = style);
    }

    pub fn set_tray_icon_color(mut self: Pin<&mut Self>, node_id: u32, color: QString) {
        let Some(key) = self.tray_key_for(node_id) else { return };
        let color = crate::tray_icon::parse_color(&color.to_string()).filter(|c| c != crate::tray_icon::ZEST);
        self.as_mut().update_tray_icon(&key, |i| i.color = color);
    }

    pub fn set_tray_icon_letter(mut self: Pin<&mut Self>, node_id: u32, letter: QString) {
        let Some(key) = self.tray_key_for(node_id) else { return };
        let text = letter.to_string();
        let letter = if text.trim().eq_ignore_ascii_case(vol::AUTO_LETTER) {
            Some(vol::AUTO_LETTER.to_string())
        } else {
            crate::tray_icon::parse_letter(&text).map(String::from)
        };
        self.as_mut().update_tray_icon(&key, |i| i.letter = letter);
    }

    pub fn set_master_volume(mut self: Pin<&mut Self>, node_id: u32, on: bool) {
        let Some(n) = self.rust().graph.as_ref().and_then(|g| g.get_node(node_id)) else {
            return;
        };
        let key = self.volume_key(&n);
        if on {
            self.as_mut().set_master_key(Some(key));
        } else if self.rust().volumes.is_master(&key) {
            self.as_mut().set_master_key(None);
        }
    }

    pub fn volume_shortcuts_status(self: Pin<&mut Self>) -> QString {
        use crate::shortcuts::Status;
        let text = match self.rust().shortcuts.as_ref().map(|s| s.status()) {
            None => "off".to_string(),
            Some(Status::Starting) => "starting".to_string(),
            Some(Status::Active) => "active".to_string(),
            Some(Status::Unavailable(e)) => format!("unavailable: {e}"),
        };
        QString::from(&text)
    }
}
