use super::*;

struct PluginAddition {
    uri: String,
    instance_id: u64,
    stable_id: String,
    display_name: String,
    format: crate::plugin::PluginFormat,
    scan_info: Option<crate::plugin::PluginInfo>,
}

struct PresetDefaults {
    name: Option<String>,
    values: Vec<(usize, f32)>,
    lv2_state: Vec<crate::lv2::state::StateEntry>,
}

impl qobject::AppController {
    pub fn add_plugin(mut self: Pin<&mut Self>, uri: QString) -> QString {
        let uri_str: String = uri.to_string();

        let Some((display_name, mut initial_params, plugin_format)) =
            self.plugin_add_describe(&uri_str)
        else {
            return QString::from("");
        };
        let defaults =
            self.plugin_add_preset_defaults(&uri_str, plugin_format, &mut initial_params);

        let instance_id = self.rust().next_instance_id;
        self.as_mut().rust_mut().next_instance_id += 1;

        let scan_info = self.plugin_add_scan_info(&uri_str, plugin_format);
        let stable_id = uuid::Uuid::new_v4().to_string();
        let added = PluginAddition {
            uri: uri_str,
            instance_id,
            stable_id,
            display_name,
            format: plugin_format,
            scan_info,
        };

        self.as_mut().forget_plugin_links(&added.display_name);
        self.as_mut()
            .plugin_add_select_preset(&added, defaults.name.as_deref());
        self.as_mut()
            .plugin_add_register(&added, initial_params, &defaults.lv2_state);
        self.plugin_add_send(&added, defaults);

        persist_active_plugins(self.rust().plugin_manager.as_ref());

        self.as_mut().plugin_add_join_viewed_subgraph(&added.stable_id);

        QString::from(&added.display_name)
    }

    fn plugin_add_describe(
        &self,
        uri_str: &str,
    ) -> Option<(
        String,
        Vec<crate::lv2::Lv2ParameterValue>,
        crate::plugin::PluginFormat,
    )> {
        let mgr = self.rust().plugin_manager.as_ref()?;
        let plugin = mgr.find_plugin(uri_str);
        let base_name = plugin
            .map(|p| p.name.clone())
            .unwrap_or_else(|| uri_str.to_string());
        let name = self.unique_display_name(&base_name);
        let format = plugin
            .map(|p| p.format)
            .unwrap_or(crate::plugin::PluginFormat::Lv2);
        let params: Vec<crate::lv2::Lv2ParameterValue> =
            plugin.map(control_input_defaults).unwrap_or_default();
        Some((name, params, format))
    }

    fn plugin_add_preset_defaults(
        &self,
        uri_str: &str,
        plugin_format: crate::plugin::PluginFormat,
        initial_params: &mut [crate::lv2::Lv2ParameterValue],
    ) -> PresetDefaults {
        let default_preset = self
            .rust()
            .presets
            .default_name(uri_str)
            .map(str::to_string);
        let mut default_values: Vec<(usize, f32)> = Vec::new();
        let mut default_state: Vec<crate::lv2::state::StateEntry> = Vec::new();
        if let Some(ref name) = default_preset
            && let Some(preset) = self.rust().presets.get(uri_str, name)
        {
            if plugin_format == crate::plugin::PluginFormat::Lv2 {
                default_state = preset.lv2_state.clone();
            }
            default_values = crate::presets::values_to_apply(preset, initial_params);
            for (port_index, value) in &default_values {
                if let Some(p) = initial_params
                    .iter_mut()
                    .find(|p| p.port_index == *port_index)
                {
                    p.value = *value;
                }
            }
        }
        PresetDefaults {
            name: default_preset,
            values: default_values,
            lv2_state: default_state,
        }
    }

    fn plugin_add_scan_info(
        &self,
        uri_str: &str,
        plugin_format: crate::plugin::PluginFormat,
    ) -> Option<crate::plugin::PluginInfo> {
        self.rust()
            .plugin_manager
            .as_ref()
            .and_then(|mgr| mgr.find_plugin_with_format(uri_str, plugin_format))
            .filter(|info| info.format != crate::plugin::PluginFormat::Lv2)
            .cloned()
    }

    fn plugin_add_select_preset(
        mut self: Pin<&mut Self>,
        added: &PluginAddition,
        default_preset: Option<&str>,
    ) {
        if let Some(name) = default_preset {
            self.as_mut()
                .rust_mut()
                .presets
                .select(&added.stable_id, Some(name));
            persist_presets(&self.rust().presets);
            if added.format == crate::plugin::PluginFormat::Lv2 {
                crate::presets::restore_preset_files(&added.uri, &added.stable_id, name);
            }
        }
    }

    fn plugin_add_register(
        mut self: Pin<&mut Self>,
        added: &PluginAddition,
        initial_params: Vec<crate::lv2::Lv2ParameterValue>,
        default_state: &[crate::lv2::state::StateEntry],
    ) {
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            let info = crate::lv2::Lv2InstanceInfo {
                id: added.instance_id,
                stable_id: added.stable_id.clone(),
                plugin_uri: added.uri.clone(),
                format: added.format,
                scan_info: added.scan_info.clone(),
                display_name: added.display_name.clone(),
                pw_node_id: None,
                parameters: initial_params,
                outputs: Vec::new(),
                active: true,
                bypassed: false,
                enabled: true,
                lv2_state: default_state.to_vec(),
                plugin_state: None,
                port_names: Default::default(),
                run_state: Default::default(),
            };
            mgr.register_instance(info);
        }
    }

    fn plugin_add_send(&self, added: &PluginAddition, defaults: PresetDefaults) {
        let instance_id = added.instance_id;
        let format_str = added.format.as_str().to_string();
        if let Some(ref tx) = self.rust().cmd_tx {
            log::info!(
                "Adding plugin: uri={} instance_id={} name={} format={}",
                added.uri,
                instance_id,
                added.display_name,
                format_str
            );
            let _ = tx.send(PwCommand::AddPlugin {
                plugin_uri: added.uri.clone(),
                instance_id,
                display_name: added.display_name.clone(),
                format: format_str,
                scan_info: added.scan_info.clone(),
                lv2_state: defaults.lv2_state,
                plugin_state: None,
                stable_id: added.stable_id.clone(),
                enabled: true,
                hold: false,
            });
            for (port_index, value) in defaults.values {
                let _ = tx.send(PwCommand::SetPluginParameter {
                    instance_id,
                    port_index,
                    value,
                });
            }
        }
    }

    fn plugin_add_join_viewed_subgraph(mut self: Pin<&mut Self>, stable_id: &str) {
        if let Some(view) = self.rust().subgraphs.view.clone() {
            if let Some(def) = self.as_mut().rust_mut().subgraphs.find_mut(&view) {
                def.members.push(stable_id.to_string());
            }
            self.as_mut().persist_subgraphs();
            self.as_mut().subgraphs_changed();
        }
    }
}

fn control_input_defaults(p: &crate::plugin::PluginInfo) -> Vec<crate::lv2::Lv2ParameterValue> {
    p.ports
        .iter()
        .filter(|port| port.port_type == crate::lv2::Lv2PortType::ControlInput)
        .map(|port| crate::lv2::Lv2ParameterValue {
            port_index: port.index,
            symbol: port.symbol.clone(),
            name: port.name.clone(),
            value: port.default_value,
            min: port.min_value,
            max: port.max_value,
            default: port.default_value,
            is_toggle: port.is_toggle,
        })
        .collect()
}
