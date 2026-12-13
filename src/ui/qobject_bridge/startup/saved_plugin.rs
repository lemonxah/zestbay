use super::*;

struct RestoredInstance {
    instance_id: u64,
    stable_id: String,
    format: crate::plugin::PluginFormat,
    scan_info: Option<crate::plugin::PluginInfo>,
    plugin_state: Option<Vec<u8>>,
}

impl qobject::AppController {
    pub(in crate::ui::qobject_bridge) fn spawn_saved_plugin(
        mut self: Pin<&mut Self>,
        sp: SavedPlugin,
    ) -> (u64, String) {
        let instance_id = self.rust().next_instance_id;
        self.as_mut().rust_mut().next_instance_id += 1;

        let restored_params = self.startup_saved_parameters(&sp);

        let sid = if sp.stable_id.is_empty() {
            uuid::Uuid::new_v4().to_string()
        } else {
            sp.stable_id.clone()
        };

        let plugin_format = saved_plugin_format(&sp.format);

        let plugin_state = sp.decode_plugin_state();
        let scan_info = self.startup_saved_scan_info(&sp, plugin_format);
        let restored = RestoredInstance {
            instance_id,
            stable_id: sid,
            format: plugin_format,
            scan_info,
            plugin_state,
        };

        self.as_mut()
            .startup_register_saved(&sp, &restored, restored_params);

        if sp.kept_off {
            log::info!(
                "Not loading plugin {} ({}): it is kept off",
                sp.display_name,
                sp.uri
            );
            return (instance_id, restored.stable_id);
        }

        log::info!(
            "Restoring plugin: {} ({}) [{}]",
            sp.display_name,
            sp.uri,
            sp.format
        );
        self.as_mut().send_or_defer_plugin(PwCommand::AddPlugin {
            plugin_uri: sp.uri,
            instance_id,
            display_name: sp.display_name,
            format: sp.format,
            scan_info: restored.scan_info,
            lv2_state: sp.lv2_state,
            plugin_state: restored.plugin_state,
            stable_id: restored.stable_id.clone(),
            enabled: sp.enabled,
            hold: false,
        });
        (instance_id, restored.stable_id)
    }

    fn startup_saved_parameters(&self, sp: &SavedPlugin) -> Vec<crate::lv2::Lv2ParameterValue> {
        if let Some(ref mgr) = self.rust().plugin_manager {
            if let Some(plugin_info) = mgr.find_plugin(&sp.uri) {
                saved_values_on_known_ports(plugin_info, sp)
            } else {
                saved_values_without_ports(sp)
            }
        } else {
            Vec::new()
        }
    }

    fn startup_saved_scan_info(
        &self,
        sp: &SavedPlugin,
        plugin_format: crate::plugin::PluginFormat,
    ) -> Option<crate::plugin::PluginInfo> {
        sp.usable_scan_info().or_else(|| {
            self.rust()
                .plugin_manager
                .as_ref()
                .and_then(|mgr| mgr.find_plugin_with_format(&sp.uri, plugin_format))
                .filter(|info| info.format != crate::plugin::PluginFormat::Lv2)
                .cloned()
        })
    }

    fn startup_register_saved(
        mut self: Pin<&mut Self>,
        sp: &SavedPlugin,
        restored: &RestoredInstance,
        restored_params: Vec<crate::lv2::Lv2ParameterValue>,
    ) {
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            let info = crate::lv2::Lv2InstanceInfo {
                id: restored.instance_id,
                stable_id: restored.stable_id.clone(),
                plugin_uri: sp.uri.clone(),
                format: restored.format,
                scan_info: restored.scan_info.clone(),
                display_name: sp.display_name.clone(),
                pw_node_id: None,
                parameters: restored_params,
                outputs: Vec::new(),
                active: true,
                bypassed: sp.bypassed,
                enabled: sp.enabled,
                lv2_state: sp.lv2_state.clone(),
                plugin_state: restored.plugin_state.clone(),
                port_names: sp.port_names.clone(),
                run_state: if sp.kept_off {
                    crate::plugin::PluginRunState::KeptOff
                } else {
                    crate::plugin::PluginRunState::Running
                },
            };
            mgr.register_instance(info);
        }
    }
}

fn saved_values_on_known_ports(
    plugin_info: &crate::plugin::PluginInfo,
    sp: &SavedPlugin,
) -> Vec<crate::lv2::Lv2ParameterValue> {
    plugin_info
        .ports
        .iter()
        .filter(|port| port.port_type == crate::lv2::Lv2PortType::ControlInput)
        .map(|port| {
            let saved_value = sp.parameters.iter().find(|s| {
                s.port_index == port.index || (!s.symbol.is_empty() && s.symbol == port.symbol)
            });
            crate::lv2::Lv2ParameterValue {
                port_index: port.index,
                symbol: port.symbol.clone(),
                name: port.name.clone(),
                value: saved_value.map(|s| s.value).unwrap_or(port.default_value),
                min: port.min_value,
                max: port.max_value,
                default: port.default_value,
                is_toggle: port.is_toggle,
            }
        })
        .collect()
}

fn saved_values_without_ports(sp: &SavedPlugin) -> Vec<crate::lv2::Lv2ParameterValue> {
    sp.parameters
        .iter()
        .map(|p| crate::lv2::Lv2ParameterValue {
            port_index: p.port_index,
            symbol: p.symbol.clone(),
            name: String::new(),
            value: p.value,
            min: 0.0,
            max: 1.0,
            default: 0.0,
            is_toggle: false,
        })
        .collect()
}

fn saved_plugin_format(format: &str) -> crate::plugin::PluginFormat {
    match format {
        "CLAP" => crate::plugin::PluginFormat::Clap,
        "VST2" => crate::plugin::PluginFormat::Vst2,
        "VST3" => crate::plugin::PluginFormat::Vst3,
        "LADSPA" => crate::plugin::PluginFormat::Ladspa,
        _ => crate::plugin::PluginFormat::Lv2,
    }
}
