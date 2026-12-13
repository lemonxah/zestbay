use super::*;

fn parse_param(text: &str, p: &crate::plugin::ParameterValue) -> Result<f32, String> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let value = match lower.as_str() {
        "default" => p.default,
        "min" => p.min,
        "max" => p.max,
        "on" | "true" | "yes" => p.max,
        "off" | "false" | "no" => p.min,
        "toggle" => {
            if p.value > (p.min + p.max) / 2.0 {
                p.min
            } else {
                p.max
            }
        }
        _ => {
            let bad = || format!("\"{text}\" is not a value: use a number, =number, +n, -n, n%, +n%, -n%, min, max, default, on, off or toggle");
            let (sign, body) = match t.as_bytes().first() {
                Some(b'=') => (None, &t[1..]),
                Some(b'+') => (Some(1.0), &t[1..]),
                Some(b'-') => (Some(-1.0), &t[1..]),
                _ => (None, t),
            };
            if let Some(pct) = body.strip_suffix('%') {
                let n: f32 = pct.trim().parse().map_err(|_| bad())?;
                let span = (p.max - p.min) * n / 100.0;
                match sign {
                    Some(s) => p.value + s * span,
                    None => p.min + span,
                }
            } else {
                let n: f32 = body.trim().parse().map_err(|_| bad())?;
                match sign {
                    Some(s) if s > 0.0 => p.value + n,
                    Some(_) if p.min < 0.0 => -n,
                    Some(_) => p.value - n,
                    None => n,
                }
            }
        }
    };
    if !value.is_finite() {
        return Err(format!("\"{text}\" is not a value"));
    }
    Ok(value.max(p.min).min(p.max))
}

impl qobject::AppController {
    pub(super) fn control_plugins(&self) -> Reply {
        let mgr = self.rust().plugin_manager.as_ref().ok_or("ZestBay is still starting up.")?;
        let mut rows: Vec<(u64, crate::plugin::PluginInstanceInfo)> =
            mgr.active_instances().iter().map(|(id, i)| (*id, i.clone())).collect();
        rows.sort_by_key(|(id, _)| *id);
        let out: Vec<Value> = rows.iter().map(|(id, i)| self.plugin_json(*id, i)).collect();
        Ok((json!(out), false))
    }

    pub(super) fn control_catalog(&self, query: Option<String>, format: Option<String>) -> Reply {
        let mgr = self.rust().plugin_manager.as_ref().ok_or("ZestBay is still starting up.")?;
        let lower = query.as_deref().map(str::to_lowercase).unwrap_or_default();
        let rows: Vec<Value> = mgr
            .available_plugins()
            .iter()
            .filter(|p| format.as_deref().is_none_or(|f| p.format.as_str().eq_ignore_ascii_case(f)))
            .filter(|p| lower.is_empty() || p.name.to_lowercase().contains(&lower) || p.uri.to_lowercase().contains(&lower))
            .map(|p| {
                json!({
                    "uri": p.uri,
                    "name": p.name,
                    "format": p.format.as_str(),
                    "category": p.category.display_name(),
                    "compatible": p.compatible,
                })
            })
            .collect();
        Ok((json!({ "scanning": self.rust().plugins_scanning || self.rust().plugins_rescanning, "plugins": rows }), false))
    }

    pub(super) fn control_rescan(mut self: Pin<&mut Self>) -> Reply {
        self.as_mut().rescan_plugins();
        Ok((json!({ "started": true }), false))
    }

    pub(super) fn control_plugin_show(mut self: Pin<&mut Self>, plugin: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let info = self.plugin_info(id)?;
        let mut v = self.plugin_json(id, &info);
        v["params"] = json!(info.parameters.iter().map(param_json).collect::<Vec<_>>());
        if let Some(node_id) = info.pw_node_id {
            v["presets"] = Self::json_call(self.as_mut().get_plugin_presets_json(node_id));
        }
        v["outputs"] = json!(info.outputs.iter().map(output_json).collect::<Vec<_>>());
        Ok((v, false))
    }

    pub(super) fn control_add_plugin(mut self: Pin<&mut Self>, query: &str, format: Option<&str>) -> Reply {
        let (uri, name, fmt) = {
            let mgr = self.rust().plugin_manager.as_ref().ok_or("ZestBay is still starting up.")?;
            let q = query.trim();
            let lower = q.to_lowercase();
            let catalog: Vec<&crate::plugin::PluginInfo> = mgr
                .available_plugins()
                .iter()
                .filter(|p| format.is_none_or(|f| p.format.as_str().eq_ignore_ascii_case(f)))
                .collect();
            let tier = |f: &dyn Fn(&crate::plugin::PluginInfo) -> bool| -> Vec<(String, String, String)> {
                catalog
                    .iter()
                    .filter(|p| f(p))
                    .map(|p| (p.uri.clone(), p.name.clone(), p.format.as_str().to_string()))
                    .collect()
            };
            let tiers = vec![
                tier(&|p| p.uri == q),
                tier(&|p| p.name == q),
                tier(&|p| p.name.eq_ignore_ascii_case(q)),
                tier(&|p| p.name.to_lowercase().contains(&lower) || p.uri.to_lowercase().contains(&lower)),
            ];
            let scanning = self.rust().plugins_scanning || self.rust().plugins_rescanning;
            pick("plugin", q, tiers, |(uri, name, fmt): &(String, String, String)| format!("{name} [{fmt}] {uri}"))
                .map_err(|e| if scanning { format!("{e} (the plugin scan is still running)") } else { e })?
        };
        let added = self.as_mut().add_plugin(QString::from(&uri)).to_string();
        if added.is_empty() {
            return Err(format!("Could not add {name}."));
        }
        Ok((json!({ "name": added, "plugin": name, "uri": uri, "format": fmt }), true))
    }

    pub(super) fn control_plugin_remove(mut self: Pin<&mut Self>, plugin: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let info = self.plugin_info(id)?;
        match info.pw_node_id {
            Some(node_id) => self.as_mut().remove_plugin(node_id),
            None => self.as_mut().remove_plugin_by_stable_id(QString::from(&info.stable_id)),
        }
        Ok((json!({ "removed": info.display_name }), true))
    }

    pub(super) fn control_plugin_state(mut self: Pin<&mut Self>, plugin: String, action: PluginAction) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let info = self.plugin_info(id)?;
        match action {
            PluginAction::Enable => self.as_mut().set_instance_enabled(id, true),
            PluginAction::Disable => self.as_mut().set_instance_enabled(id, false),
            PluginAction::Toggle => self.as_mut().set_instance_enabled(id, !info.enabled),
            PluginAction::Bypass => self.as_mut().set_instance_bypass(id, true),
            PluginAction::Unbypass => self.as_mut().set_instance_bypass(id, false),
            PluginAction::Start => {
                self.as_mut().start_plugin(QString::from(&info.stable_id))
            }
        }
        let after = self.plugin_info(id)?;
        Ok((self.plugin_json(id, &after), true))
    }

    pub(super) fn control_plugin_ui(mut self: Pin<&mut Self>, plugin: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let node_id = self.running_node(id)?;
        self.as_mut().open_plugin_ui(node_id);
        Ok((json!({ "opened": self.plugin_info(id)?.display_name }), false))
    }

    pub(super) fn control_plugin_learn(mut self: Pin<&mut Self>, plugin: String, param: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        self.running_node(id)?;
        let info = self.plugin_info(id)?;
        let p = find_param(&info, &param)?;
        let label = format!("{} > {}", info.display_name, p.name);
        let mode = if p.is_toggle { "toggle" } else { "continuous" };
        self.as_mut().start_midi_learn(id, p.port_index as u32, QString::from(&label), QString::from(mode));
        Ok((json!({ "plugin": info.display_name, "param": param_json(&p), "learning": true }), false))
    }

    pub(super) fn control_cancel_learn(mut self: Pin<&mut Self>) -> Reply {
        self.as_mut().cancel_midi_learn();
        Ok((json!({ "learning": false }), false))
    }

    pub(super) fn control_params(&self, plugin: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let info = self.plugin_info(id)?;
        Ok((
            json!({
                "plugin": info.display_name,
                "params": info.parameters.iter().map(param_json).collect::<Vec<_>>(),
                "outputs": info.outputs.iter().map(output_json).collect::<Vec<_>>(),
            }),
            false,
        ))
    }

    pub(super) fn control_param(mut self: Pin<&mut Self>, plugin: String, param: String, value: Option<String>) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let info = self.plugin_info(id)?;
        let p = match find_param(&info, &param) {
            Ok(p) => p,
            Err(e) => {
                let Some(out) = find_output(&info, &param) else {
                    return Err(e);
                };
                if value.is_some() {
                    return Err(format!("{} is an output of {}: it can be read but not set", out.name, info.display_name));
                }
                return Ok((json!({ "plugin": info.display_name, "param": output_json(&out) }), false));
            }
        };
        match value {
            None => Ok((json!({ "plugin": info.display_name, "param": param_json(&p) }), false)),
            Some(text) => {
                let v = parse_param(&text, &p)?;
                self.as_mut().set_instance_parameter(id, p.port_index, v);
                let mut updated = p.clone();
                updated.value = v;
                Ok((json!({ "plugin": info.display_name, "param": param_json(&updated) }), true))
            }
        }
    }

    pub(super) fn control_presets(mut self: Pin<&mut Self>, plugin: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let node_id = self.running_node(id)?;
        let mut v = Self::json_call(self.as_mut().get_plugin_presets_json(node_id));
        v["plugin"] = json!(self.plugin_info(id)?.display_name);
        Ok((v, false))
    }

    pub(super) fn control_preset_load(mut self: Pin<&mut Self>, plugin: String, name: String) -> Reply {
        let id = self.resolve_plugin(&plugin)?;
        let node_id = self.running_node(id)?;
        if !self.as_mut().apply_plugin_preset(node_id, QString::from(&name)) {
            return Err(format!("{} has no preset \"{name}\"", self.plugin_info(id)?.display_name));
        }
        Ok((json!({ "plugin": self.plugin_info(id)?.display_name, "preset": name }), true))
    }

    pub(super) fn control_preset_save(mut self: Pin<&mut Self>, plugin: String, name: String) -> Reply {
        let name = name.trim().to_string();
        if name.is_empty() {
            return Err("Give the preset a name.".into());
        }
        let id = self.resolve_plugin(&plugin)?;
        let node_id = self.running_node(id)?;
        if !self.as_mut().save_plugin_preset(node_id, QString::from(&name)) {
            return Err(format!("Could not save the preset \"{name}\"."));
        }
        Ok((json!({ "plugin": self.plugin_info(id)?.display_name, "preset": name }), true))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(value: f32, min: f32, max: f32) -> crate::plugin::ParameterValue {
        crate::plugin::ParameterValue {
            port_index: 0,
            symbol: "gain".into(),
            name: "Gain".into(),
            value,
            min,
            max,
            default: 0.0,
            is_toggle: false,
        }
    }

    #[test]
    fn parameter_values() {
        let p = param(0.0, -24.0, 24.0);
        assert_eq!(parse_param("6", &p).unwrap(), 6.0);
        assert_eq!(parse_param("-6", &p).unwrap(), -6.0);
        assert_eq!(parse_param("+3", &param(2.0, -24.0, 24.0)).unwrap(), 5.0);
        assert_eq!(parse_param("50%", &p).unwrap(), 0.0);
        assert_eq!(parse_param("100", &p).unwrap(), 24.0);
        assert_eq!(parse_param("max", &p).unwrap(), 24.0);
        assert_eq!(parse_param("default", &param(5.0, -24.0, 24.0)).unwrap(), 0.0);
        let t = param(0.0, 0.0, 1.0);
        assert_eq!(parse_param("on", &t).unwrap(), 1.0);
        assert_eq!(parse_param("toggle", &t).unwrap(), 1.0);
        assert_eq!(parse_param("-0.25", &param(0.5, 0.0, 1.0)).unwrap(), 0.25);
        assert_eq!(parse_param("+10%", &param(0.5, 0.0, 1.0)).unwrap(), 0.6);
        assert_eq!(parse_param("=-3", &param(0.5, -24.0, 24.0)).unwrap(), -3.0);
        assert!(parse_param("loud", &p).is_err());
    }
}
