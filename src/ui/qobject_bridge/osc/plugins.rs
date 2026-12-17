use super::*;
use crate::osc::slug;

impl qobject::AppController {
    pub(super) fn osc_list_plugins(&self, from: SocketAddr) -> bool {
        let mut rows: Vec<(u64, String, String, bool, bool)> = self
            .rust()
            .plugin_manager
            .iter()
            .flat_map(|m| m.active_instances().iter())
            .map(|(id, i)| {
                (
                    *id,
                    slug(&i.display_name),
                    i.display_name.clone(),
                    i.enabled,
                    i.bypassed,
                )
            })
            .collect();
        rows.sort();
        for (_, key, name, enabled, bypassed) in rows {
            self.osc_reply(
                from,
                "/zestbay/plugin",
                vec![
                    OscType::String(key),
                    OscType::String(name),
                    OscType::Int(enabled as i32),
                    OscType::Int(bypassed as i32),
                ],
            );
        }
        false
    }

    pub(super) fn osc_list_params(&self, from: SocketAddr, plugin: String) -> bool {
        let Some(id) = self.find_osc_plugin(&plugin) else {
            log::debug!("OSC: no plugin \"{plugin}\"");
            return false;
        };
        let rows: Vec<(String, crate::plugin::ParameterValue)> = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(id))
            .map(|i| (slug(&i.display_name), i.parameters.clone()))
            .map(|(key, params)| params.into_iter().map(|p| (key.clone(), p)).collect())
            .unwrap_or_default();
        for (key, p) in rows {
            self.osc_reply(
                from,
                "/zestbay/param",
                vec![
                    OscType::String(key),
                    OscType::String(p.symbol),
                    OscType::String(p.name),
                    OscType::Float(p.value),
                    OscType::Float(p.min),
                    OscType::Float(p.max),
                ],
            );
        }
        false
    }

    pub(super) fn osc_enable_plugin(mut self: Pin<&mut Self>, plugin: String, enabled: bool) -> bool {
        let Some(id) = self.find_osc_plugin(&plugin) else {
            log::debug!("OSC: no plugin \"{plugin}\"");
            return false;
        };
        self.as_mut().set_instance_enabled(id, enabled);
        true
    }

    pub(super) fn osc_bypass_plugin(mut self: Pin<&mut Self>, plugin: String, bypassed: bool) -> bool {
        let Some(id) = self.find_osc_plugin(&plugin) else {
            log::debug!("OSC: no plugin \"{plugin}\"");
            return false;
        };
        self.as_mut().set_instance_bypass(id, bypassed);
        true
    }

    fn find_osc_subgraph(&self, subgraph: &str) -> Option<String> {
        let want = crate::osc::slug(subgraph);
        let found = self
            .rust()
            .subgraphs
            .defs
            .iter()
            .find(|d| d.id == subgraph || crate::osc::slug(&d.name) == want)
            .map(|d| d.id.clone());
        if found.is_none() {
            log::debug!("OSC: no subgraph \"{subgraph}\"");
        }
        found
    }

    pub(super) fn osc_bypass_subgraph(mut self: Pin<&mut Self>, subgraph: String, bypassed: bool) -> bool {
        let Some(id) = self.find_osc_subgraph(&subgraph) else { return false };
        self.as_mut().set_subgraph_bypass(QString::from(&id), bypassed);
        true
    }

    pub(super) fn osc_enable_subgraph(mut self: Pin<&mut Self>, subgraph: String, enabled: bool) -> bool {
        let Some(id) = self.find_osc_subgraph(&subgraph) else { return false };
        self.as_mut().set_subgraph_off(QString::from(&id), !enabled);
        true
    }

    pub(super) fn osc_toggle_plugin(mut self: Pin<&mut Self>, plugin: String) -> bool {
        let Some(id) = self.find_osc_plugin(&plugin) else {
            log::debug!("OSC: no plugin \"{plugin}\"");
            return false;
        };
        let enabled = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(id))
            .is_none_or(|i| i.enabled);
        self.as_mut().set_instance_enabled(id, !enabled);
        true
    }

    pub(super) fn osc_set_param(
        mut self: Pin<&mut Self>,
        plugin: String,
        param: String,
        value: f32,
        normalized: bool,
    ) -> bool {
        let Some(id) = self.find_osc_plugin(&plugin) else {
            log::debug!("OSC: no plugin \"{plugin}\"");
            return false;
        };
        let target = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(id))
            .and_then(|i| {
                let want = slug(&param);
                i.parameters
                    .iter()
                    .find(|p| p.symbol.eq_ignore_ascii_case(&param))
                    .or_else(|| {
                        i.parameters
                            .iter()
                            .find(|p| !p.name.is_empty() && slug(&p.name) == want)
                    })
                    .or_else(|| {
                        let index = param.parse::<usize>().ok()?;
                        i.parameters.iter().find(|p| p.port_index == index)
                    })
                    .cloned()
            });
        let Some(p) = target else {
            log::debug!("OSC: plugin \"{plugin}\" has no parameter \"{param}\"");
            return false;
        };
        let value = if normalized {
            p.min + value.clamp(0.0, 1.0) * (p.max - p.min)
        } else {
            value.max(p.min).min(p.max)
        };
        self.as_mut()
            .set_instance_parameter(id, p.port_index, value);
        true
    }

    pub(super) fn osc_apply_preset(mut self: Pin<&mut Self>, plugin: String, name: String) -> bool {
        let node_id = self.find_osc_plugin(&plugin).and_then(|id| {
            self.rust()
                .plugin_manager
                .as_ref()?
                .get_instance(id)?
                .pw_node_id
        });
        let Some(node_id) = node_id else {
            log::debug!("OSC: no running plugin \"{plugin}\"");
            return false;
        };
        if !self
            .as_mut()
            .apply_plugin_preset(node_id, QString::from(&name))
        {
            log::debug!("OSC: plugin \"{plugin}\" has no preset \"{name}\"");
            return false;
        }
        true
    }
}
