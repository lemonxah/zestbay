use super::*;
use crate::key_bindings::{self, KeyAction, KeyBinding, NewBinding, Steps};
use crate::shortcuts::{MasterAction, Shortcut, Shortcuts, Status};

pub(super) struct HeldKey {
    instance_id: u64,
    port_index: usize,
    release: f32,
}

impl AppController {
    pub(super) fn load_key_bindings(mut self: Pin<&mut Self>) {
        let bindings = load_config::<Vec<KeyBinding>>(key_bindings::FILE)
            .ok()
            .flatten()
            .unwrap_or_default();
        {
            let mut rust = self.as_mut().rust_mut();
            rust.key_bindings = bindings;
            rust.held_keys.clear();
        }
        self.as_mut().refresh_shortcuts();
    }

    fn persist_key_bindings(&self) {
        let bindings = &self.rust().key_bindings;
        let json = serde_json::to_string_pretty(bindings).unwrap_or_default();
        write_config(key_bindings::FILE, json.as_bytes(), bindings.is_empty());
    }

    pub(super) fn refresh_shortcuts(mut self: Pin<&mut Self>) {
        let mut wanted = match self.rust().prefs.volume_shortcuts {
            true => MasterAction::shortcuts(),
            false => Vec::new(),
        };
        wanted.extend(self.rust().key_bindings.iter().map(|b| Shortcut {
            id: b.id.clone(),
            description: b.description(),
            trigger: b.trigger.clone(),
        }));
        let running = self.rust().shortcuts.as_ref().map(|s| s.wanted());
        if running.unwrap_or_default() == wanted.as_slice() {
            return;
        }
        self.as_mut().release_held_keys();
        let previous = self.as_mut().rust_mut().shortcuts.take();
        if wanted.is_empty() && previous.is_none() {
            return;
        }
        let waker = self.waker();
        let wake = Box::new(move || {
            if let Some(waker) = &waker {
                waker();
            }
        });
        self.as_mut().rust_mut().shortcuts = Some(Shortcuts::start(wanted, previous, wake));
    }

    pub(super) fn poll_shortcuts(mut self: Pin<&mut Self>) {
        let events = match self.rust().shortcuts.as_ref() {
            Some(s) => s.take(),
            None => return,
        };
        for event in events {
            match MasterAction::from_id(&event.id) {
                Some(_) if !event.down => {}
                Some(MasterAction::VolumeUp) => self.as_mut().step_master(1),
                Some(MasterAction::VolumeDown) => self.as_mut().step_master(-1),
                Some(MasterAction::Mute) => self.as_mut().toggle_master_mute(),
                None if event.down => self.as_mut().key_pressed(&event.id),
                None => self.as_mut().key_released(&event.id),
            }
        }
    }

    fn key_pressed(mut self: Pin<&mut Self>, id: &str) {
        let Some(binding) = self.rust().key_bindings.iter().find(|b| b.id == id).cloned() else {
            return;
        };
        if binding.action.is_hold() && self.rust().held_keys.contains_key(id) {
            return;
        }
        let Some((instance_id, param, steps)) = self.bound_param(&binding) else {
            log::debug!("Global shortcut {id}: its plugin is not loaded");
            return;
        };
        if binding.action.is_hold() {
            let held = HeldKey {
                instance_id,
                port_index: param.port_index,
                release: binding.at_rest(&param).unwrap_or(param.value),
            };
            self.as_mut().rust_mut().held_keys.insert(id.to_string(), held);
        }
        let value = binding.pressed(&param, steps);
        self.as_mut().set_param_by_key(instance_id, param.port_index, value);
    }

    fn key_released(mut self: Pin<&mut Self>, id: &str) {
        if let Some(held) = self.as_mut().rust_mut().held_keys.remove(id) {
            self.as_mut()
                .set_param_by_key(held.instance_id, held.port_index, held.release);
        }
    }

    pub(super) fn release_held_keys(mut self: Pin<&mut Self>) {
        for (_, held) in std::mem::take(&mut self.as_mut().rust_mut().held_keys) {
            self.as_mut()
                .set_param_by_key(held.instance_id, held.port_index, held.release);
        }
    }

    fn set_param_by_key(mut self: Pin<&mut Self>, instance_id: u64, port_index: usize, value: f32) {
        let known = self
            .rust()
            .plugin_manager
            .as_ref()
            .is_some_and(|mgr| mgr.get_instance(instance_id).is_some());
        if !known {
            return;
        }
        self.as_mut().apply_plugin_param(instance_id, port_index, value);
        if self.is_volume_param(instance_id, port_index) {
            self.as_mut().graph_changed();
        }
    }

    fn bound_param(&self, binding: &KeyBinding) -> Option<(u64, crate::plugin::ParameterValue, Steps)> {
        let mgr = self.rust().plugin_manager.as_ref()?;
        let instance_id = mgr.instance_id_for_stable_id(&binding.stable_id)?;
        let info = mgr.get_instance(instance_id)?;
        let param = binding.find_param(&info.parameters)?.clone();
        let steps = info
            .scan_info
            .as_ref()
            .or_else(|| mgr.find_plugin_with_format(&info.plugin_uri, info.format))
            .and_then(|plugin| plugin.ports.iter().find(|p| p.index == param.port_index))
            .map(|port| Steps {
                count: port.step_count,
                logarithmic: port.is_logarithmic,
            })
            .unwrap_or_default();
        Some((instance_id, param, steps))
    }

    pub(super) fn rest_momentary_params(mut self: Pin<&mut Self>) {
        let mut resting: Vec<(u64, usize, f32)> = self
            .rust()
            .key_bindings
            .iter()
            .filter_map(|b| {
                let (instance_id, param, _) = self.bound_param(b)?;
                Some((instance_id, param.port_index, b.at_rest(&param)?))
            })
            .collect();
        resting.extend(
            self.rust()
                .midi_mappings
                .iter()
                .filter(|m| m.mode == crate::midi::MappingMode::Momentary)
                .filter_map(|m| {
                    let mgr = self.rust().plugin_manager.as_ref()?;
                    let info = mgr.get_instance(m.target.instance_id)?;
                    let param = info.parameters.iter().find(|p| p.port_index == m.target.port_index)?;
                    Some((m.target.instance_id, param.port_index, param.min))
                }),
        );
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            for (instance_id, port_index, value) in resting {
                mgr.update_parameter(instance_id, port_index, value);
            }
        }
    }

    pub(super) fn drop_plugin_key_bindings(mut self: Pin<&mut Self>, stable_id: &str) {
        if self.rust().session_swap.is_some()
            || !self.rust().key_bindings.iter().any(|b| b.stable_id == stable_id)
        {
            return;
        }
        self.as_mut()
            .rust_mut()
            .key_bindings
            .retain(|b| b.stable_id != stable_id);
        self.persist_key_bindings();
        self.as_mut().refresh_shortcuts();
    }

    fn shortcuts_status(&self) -> String {
        match self.rust().shortcuts.as_ref().map(|s| s.status()) {
            None => "off".to_string(),
            Some(Status::Starting) => "starting".to_string(),
            Some(Status::Active) => "active".to_string(),
            Some(Status::Unavailable(e)) => format!("unavailable: {e}"),
        }
    }
}

impl AppController {
    pub fn volume_shortcuts_status(self: Pin<&mut Self>) -> String {
        match self.rust().prefs.volume_shortcuts {
            true => String::from(&self.shortcuts_status()),
            false => String::from("off"),
        }
    }

    pub fn get_key_bindings_json(self: Pin<&mut Self>, instance_id: u64) -> String {
        let info = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.get_instance(instance_id));
        let bindings: Vec<serde_json::Value> = info
            .map(|info| {
                self.rust()
                    .key_bindings
                    .iter()
                    .filter(|b| b.stable_id == info.stable_id)
                    .filter_map(|b| {
                        let param = b.find_param(&info.parameters)?;
                        let key = self.rust().shortcuts.as_ref().and_then(|s| s.key(&b.id));
                        Some(serde_json::json!({
                            "id": b.id,
                            "portIndex": param.port_index,
                            "action": b.action.as_str(),
                            "value": b.value,
                            "trigger": b.trigger,
                            "key": key.unwrap_or_default(),
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        String::from(
            &serde_json::json!({
                "status": self.shortcuts_status(),
                "hyprland": std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE").is_some(),
                "canConfigure": self.rust().shortcuts.as_ref().is_some_and(|s| s.can_configure()),
                "bindings": bindings,
            })
            .to_string(),
        )
    }

    pub fn open_shortcut_settings(self: Pin<&mut Self>) {
        let waker = self.waker();
        if let Some(shortcuts) = self.rust().shortcuts.as_ref() {
            shortcuts.configure(move |error| {
                push_config_error(error);
                if let Some(waker) = &waker {
                    waker();
                }
            });
        }
    }

    pub fn set_key_binding(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        port_index: u32,
        action: String,
        trigger: String,
    ) {
        let Some(action) = KeyAction::parse(&action.to_string()) else {
            log::warn!("Unknown key action '{action}'");
            return;
        };
        if key_bindings::is_for_typing(&trigger) {
            log::warn!("set_key_binding: {trigger} is for typing");
            return;
        }
        let target = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.get_instance(instance_id))
            .and_then(|info| {
                let param = info.parameters.iter().find(|p| p.port_index == port_index as usize)?;
                Some((info.stable_id.clone(), info.display_name.clone(), param.clone()))
            });
        let Some((stable_id, plugin, param)) = target else {
            log::warn!("set_key_binding: no parameter {port_index} on instance {instance_id}");
            return;
        };
        if action.is_switch() != param.is_toggle {
            log::warn!("set_key_binding: {} does not fit {}", action.as_str(), param.name);
            return;
        }
        key_bindings::bind(
            &mut self.as_mut().rust_mut().key_bindings,
            NewBinding {
                stable_id: &stable_id,
                plugin: &plugin,
                param: &param,
                action,
                trigger: &trigger.to_string(),
            },
        );
        self.persist_key_bindings();
        self.as_mut().refresh_shortcuts();
    }

    pub fn set_key_binding_mode(mut self: Pin<&mut Self>, id: String, mode: String) {
        let id = id.to_string();
        let Some(action) = KeyAction::parse(&mode.to_string()).filter(|a| a.is_switch()) else {
            log::warn!("Unknown key mode '{mode}'");
            return;
        };
        self.as_mut().key_released(&id);
        let mut rust = self.as_mut().rust_mut();
        let Some(binding) = rust.key_bindings.iter_mut().find(|b| b.id == id && b.action.is_switch()) else {
            return;
        };
        binding.action = action;
        self.persist_key_bindings();
    }

    pub fn remove_key_binding(mut self: Pin<&mut Self>, id: String) {
        let id = id.to_string();
        self.as_mut().key_released(&id);
        self.as_mut().rust_mut().key_bindings.retain(|b| b.id != id);
        self.persist_key_bindings();
        self.as_mut().refresh_shortcuts();
    }
}
