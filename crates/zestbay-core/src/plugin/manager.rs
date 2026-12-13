use std::collections::HashMap;

use super::types::*;

pub struct PluginManager {
    available_plugins: Vec<PluginInfo>,
    active_instances: HashMap<PluginInstanceId, PluginInstanceInfo>,
    startup_complete: bool,
    #[allow(dead_code)]
    pub sample_rate: f64,
}

fn first_sharing<'a>(plugins: &'a [PluginInfo], id: &str) -> Option<&'a PluginInfo> {
    plugins
        .iter()
        .filter(|plugin| crate::clap::scanner::shares_id(plugin, id))
        .min_by(|a, b| a.uri.cmp(&b.uri))
}

impl PluginManager {
    pub fn new() -> Self {
        Self {
            available_plugins: Vec::new(),
            active_instances: HashMap::new(),
            startup_complete: false,
            sample_rate: 48000.0,
        }
    }

    pub fn startup_complete(&self) -> bool {
        self.startup_complete
    }

    pub fn finish_startup(&mut self) {
        self.startup_complete = true;
    }

    pub fn reset_for_new_session(&mut self) {
        self.active_instances.clear();
        self.startup_complete = false;
    }

    pub fn set_available_plugins(&mut self, plugins: Vec<PluginInfo>) {
        for instance in self.active_instances.values_mut() {
            if instance.format != PluginFormat::Lv2
                && let Some(info) = plugins
                    .iter()
                    .find(|p| p.uri == instance.plugin_uri && p.format == instance.format)
                    .or_else(|| first_sharing(&plugins, &instance.plugin_uri))
            {
                instance.scan_info = Some(info.clone());
            }
        }
        self.available_plugins = plugins;
    }

    pub fn available_plugins(&self) -> &[PluginInfo] {
        &self.available_plugins
    }

    pub fn find_plugin(&self, uri: &str) -> Option<&PluginInfo> {
        self.available_plugins
            .iter()
            .find(|p| p.uri == uri)
            .or_else(|| first_sharing(&self.available_plugins, uri))
            .or_else(|| crate::ladspa::builtin::info(uri))
    }

    pub fn ui_twin(&self, plugin: &PluginInfo) -> Option<&PluginInfo> {
        if plugin.has_ui || plugin.format != PluginFormat::Ladspa || plugin.ladspa_ids.is_empty() {
            return None;
        }
        self.available_plugins.iter().find(|p| {
            p.format == PluginFormat::Lv2
                && p.has_ui
                && p.compatible
                && p.ladspa_ids.iter().any(|id| plugin.ladspa_ids.contains(id))
        })
    }

    pub fn find_plugin_with_format(&self, uri: &str, format: PluginFormat) -> Option<&PluginInfo> {
        self.available_plugins
            .iter()
            .find(|p| p.uri == uri && p.format == format)
            .or_else(|| first_sharing(&self.available_plugins, uri).filter(|p| p.format == format))
            .or_else(|| crate::ladspa::builtin::info(uri).filter(|p| p.format == format))
    }

    pub fn register_instance(&mut self, info: PluginInstanceInfo) {
        self.active_instances.insert(info.id, info);
    }

    pub fn set_instance_pw_node_id(&mut self, instance_id: PluginInstanceId, pw_node_id: u32) {
        if let Some(info) = self.active_instances.get_mut(&instance_id) {
            info.pw_node_id = Some(pw_node_id);
        }
    }

    pub fn remove_instance(&mut self, instance_id: PluginInstanceId) {
        self.active_instances.remove(&instance_id);
    }

    pub fn update_parameter(
        &mut self,
        instance_id: PluginInstanceId,
        port_index: usize,
        value: f32,
    ) {
        if let Some(info) = self.active_instances.get_mut(&instance_id) {
            if let Some(param) = info
                .parameters
                .iter_mut()
                .find(|p| p.port_index == port_index)
            {
                param.value = value;
            } else {
                info.parameters.push(ParameterValue {
                    port_index,
                    symbol: String::new(),
                    name: String::new(),
                    value,
                    min: 0.0,
                    max: 1.0,
                    default: 0.0,
                    is_toggle: false,
                });
            }
        }
    }

    pub fn update_output(&mut self, instance_id: PluginInstanceId, output: ParameterValue) {
        let Some(info) = self.active_instances.get_mut(&instance_id) else {
            return;
        };
        match info.outputs.iter_mut().find(|o| o.port_index == output.port_index) {
            Some(known) => *known = output,
            None => info.outputs.push(output),
        }
    }

    pub fn describe_parameters(
        &mut self,
        instance_id: PluginInstanceId,
        described: Vec<ParameterValue>,
    ) {
        let Some(info) = self.active_instances.get_mut(&instance_id) else {
            return;
        };
        let known = std::mem::take(&mut info.parameters);
        info.parameters = described
            .into_iter()
            .map(|mut d| {
                let held = known
                    .iter()
                    .find(|k| !k.symbol.is_empty() && k.symbol == d.symbol)
                    .or_else(|| known.iter().find(|k| k.port_index == d.port_index));
                if let Some(k) = held
                    && k.value.is_finite()
                {
                    d.value = k.value;
                }
                d
            })
            .collect();
    }

    pub fn active_instances(&self) -> &HashMap<PluginInstanceId, PluginInstanceInfo> {
        &self.active_instances
    }

    pub fn get_instance(&self, id: PluginInstanceId) -> Option<&PluginInstanceInfo> {
        self.active_instances.get(&id)
    }

    pub fn get_instance_mut(&mut self, id: PluginInstanceId) -> Option<&mut PluginInstanceInfo> {
        self.active_instances.get_mut(&id)
    }

    pub fn find_by_stable_id(&self, stable_id: &str) -> Option<&PluginInstanceInfo> {
        self.active_instances
            .values()
            .find(|info| info.stable_id == stable_id)
    }

    pub fn instance_id_for_stable_id(&self, stable_id: &str) -> Option<PluginInstanceId> {
        self.active_instances
            .iter()
            .find(|(_, info)| info.stable_id == stable_id)
            .map(|(id, _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(port_index: usize, symbol: &str, name: &str, value: f32, max: f32) -> ParameterValue {
        ParameterValue {
            port_index,
            symbol: symbol.to_string(),
            name: name.to_string(),
            value,
            min: 0.0,
            max,
            default: 0.5,
            is_toggle: false,
        }
    }

    fn manager_with(parameters: Vec<ParameterValue>) -> PluginManager {
        let mut manager = PluginManager::new();
        manager.register_instance(PluginInstanceInfo {
            id: 1,
            stable_id: "sid".to_string(),
            plugin_uri: "urn:test".to_string(),
            format: PluginFormat::Lv2,
            scan_info: None,
            display_name: "Test".to_string(),
            pw_node_id: None,
            parameters,
            outputs: Vec::new(),
            active: true,
            bypassed: false,
            enabled: true,
            lv2_state: Vec::new(),
            plugin_state: None,
            port_names: Default::default(),
            run_state: Default::default(),
        });
        manager
    }

    fn catalog_entry(
        uri: &str,
        format: PluginFormat,
        has_ui: bool,
        compatible: bool,
        ladspa_ids: Vec<u64>,
    ) -> PluginInfo {
        PluginInfo {
            uri: uri.to_string(),
            name: uri.to_string(),
            format,
            category: crate::plugin::types::PluginCategory::from_class_label("Plugin"),
            author: None,
            ports: Vec::new(),
            audio_inputs: 2,
            audio_outputs: 2,
            control_inputs: 0,
            control_outputs: 0,
            required_features: Vec::new(),
            compatible,
            has_ui,
            library_path: String::new(),
            ladspa_ids,
        }
    }

    #[test]
    fn ui_twin_is_the_lv2_plugin_replacing_a_ladspa_one() {
        let mut manager = PluginManager::new();
        manager.set_available_plugins(vec![
            catalog_entry("ladspa:scope", PluginFormat::Ladspa, false, true, vec![5002173]),
            catalog_entry("ladspa:other", PluginFormat::Ladspa, false, true, vec![77]),
            catalog_entry("ladspa:anon", PluginFormat::Ladspa, false, true, Vec::new()),
            catalog_entry("lv2:headless", PluginFormat::Lv2, false, true, vec![77]),
            catalog_entry("lv2:broken", PluginFormat::Lv2, true, false, vec![77]),
            catalog_entry("lv2:scope", PluginFormat::Lv2, true, true, vec![5002173]),
        ]);
        let catalog = manager.available_plugins().to_vec();
        assert_eq!(
            manager.ui_twin(&catalog[0]).map(|p| p.uri.as_str()),
            Some("lv2:scope")
        );
        assert!(manager.ui_twin(&catalog[1]).is_none());
        assert!(manager.ui_twin(&catalog[2]).is_none());
        assert!(manager.ui_twin(&catalog[5]).is_none());
    }

    #[test]
    fn described_parameters_take_metadata_and_keep_saved_values() {
        let mut manager = manager_with(vec![
            param(0, "gain", "", 12.0, 1.0),
            param(1, "", "", 0.25, 1.0),
        ]);
        manager.describe_parameters(
            1,
            vec![
                param(3, "gain", "Gain", 0.0, 24.0),
                param(1, "mix", "Mix", 1.0, 1.0),
                param(2, "tone", "Tone", 0.7, 1.0),
            ],
        );
        let params = &manager.get_instance(1).unwrap().parameters;
        assert_eq!(params.len(), 3);
        assert_eq!((params[0].port_index, params[0].name.as_str()), (3, "Gain"));
        assert_eq!((params[0].value, params[0].max), (12.0, 24.0));
        assert_eq!((params[1].name.as_str(), params[1].value), ("Mix", 0.25));
        assert_eq!((params[2].name.as_str(), params[2].value), ("Tone", 0.7));
    }

    #[test]
    fn described_parameters_fill_an_instance_that_had_none() {
        let mut manager = manager_with(Vec::new());
        manager.describe_parameters(1, vec![param(0, "param_7", "Cutoff", 0.3, 1.0)]);
        let params = &manager.get_instance(1).unwrap().parameters;
        assert_eq!(params.len(), 1);
        assert_eq!((params[0].name.as_str(), params[0].value), ("Cutoff", 0.3));
        manager.describe_parameters(99, vec![param(0, "x", "X", 0.0, 1.0)]);
    }
}
