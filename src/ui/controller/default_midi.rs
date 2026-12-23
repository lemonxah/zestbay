use super::*;

const FILE: &str = "default_midi.txt";

fn device_name(key: &str) -> Option<String> {
    let name = key.split_once(':').map_or(key, |(_, name)| name);
    (!name.is_empty()).then(|| name.to_string())
}

fn saved_default_midi() -> String {
    std::fs::read_to_string(config_path(FILE)).map(|key| key.trim().to_string()).unwrap_or_default()
}

impl AppController {
    pub fn get_default_midi(self: Pin<&mut Self>) -> String {
        self.rust().default_midi_key.clone().unwrap_or_else(saved_default_midi)
    }

    pub fn set_default_midi(mut self: Pin<&mut Self>, key: String) {
        let path = config_path(FILE);
        if key.is_empty() {
            let _ = std::fs::remove_file(&path);
            log::info!("Cleared default MIDI device");
        } else if write_atomic(&path, key.as_bytes()).is_ok() {
            log::info!("Set default MIDI device: {key}");
        }
        self.as_mut().refresh_midi_state();
        self.as_mut().use_default_midi(key);
        self.as_mut().rust_mut().rules_apply_pending = true;
    }

    pub(super) fn load_default_midi(mut self: Pin<&mut Self>) {
        self.as_mut().use_default_midi(saved_default_midi());
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.expect_midi_to_return();
        }
    }

    fn use_default_midi(mut self: Pin<&mut Self>, key: String) {
        let device = device_name(&key);
        let mut rust = self.as_mut().rust_mut();
        rust.default_midi_key = Some(key);
        if let Some(ref mut patchbay) = rust.patchbay {
            patchbay.set_default_midi(device);
        }
    }

    pub(super) fn refresh_midi_state(mut self: Pin<&mut Self>) {
        let rust = self.rust();
        let settling = rust.pw_reconnecting
            || !rust.restore_instance_ids.is_empty()
            || !rust.reconnect_instances.is_empty()
            || !rust.plugin_manager.as_ref().is_some_and(|mgr| mgr.startup_complete());
        let spoken_for = self.midi_inputs_spoken_for();
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.set_midi_state(settling, spoken_for);
        }
    }

    fn midi_inputs_spoken_for(&self) -> std::collections::HashSet<u32> {
        let rust = self.rust();
        let Some(graph) = rust.graph.as_ref() else {
            return Default::default();
        };
        let nodes = graph.get_all_nodes();
        let returning = rust.pending_links.iter().filter_map(|p| match find_saved_link_ports(graph, &nodes, &p.link) {
            (Some(_), input) => input,
            _ => None,
        });
        let grouped = self
            .member_nodes()
            .into_iter()
            .filter(|(stable_id, _)| rust.subgraphs.owner_of(stable_id).is_some())
            .flat_map(|(_, node)| graph.get_input_ports(node))
            .map(|port| port.id);
        returning.chain(grouped).collect()
    }

    pub(super) fn forget_midi_plugin(mut self: Pin<&mut Self>, instance_id: u64) {
        let info = self.rust().plugin_manager.as_ref().and_then(|mgr| mgr.get_instance(instance_id));
        let Some(name) = info.map(|info| info.display_name.clone()) else {
            return;
        };
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.forget_midi_plugin(&name);
        }
    }

    pub(super) fn find_midi_device(&self, query: &str) -> Option<(String, String)> {
        let rust = self.rust();
        let devices: Vec<(String, String)> = rust
            .patchbay
            .as_ref()?
            .midi_devices()
            .into_iter()
            .map(|(name, node)| {
                let key = match node.is_bridge {
                    true => format!("MidiBridge:{name}"),
                    false => layout_key(&node, rust.plugin_manager.as_ref()),
                };
                (key, name)
            })
            .collect();
        let found = |same: &dyn Fn(&str) -> bool| devices.iter().find(|(key, name)| same(name) || same(key)).cloned();
        let q = query.trim();
        found(&|text| text == q)
            .or_else(|| found(&|text| text.eq_ignore_ascii_case(q)))
    }

    pub(super) fn midi_device_names(&self) -> Vec<String> {
        let devices = self.rust().patchbay.as_ref().map(PatchbayManager::midi_devices);
        devices.unwrap_or_default().into_iter().map(|(name, _)| name).collect()
    }
}
