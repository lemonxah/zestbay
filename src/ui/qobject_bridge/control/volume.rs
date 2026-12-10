use super::*;

fn parse_ceiling(options: &zestbay_ctl::VolumeOptions) -> Result<Option<Option<f32>>, String> {
    let max = match options.max.as_deref() {
        Some("default") | Some("") => Some(None),
        Some(text) => {
            let t = text.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
            Some(Some(t.parse::<f32>().map_err(|_| format!("\"{text}\" is not a number; use a value or default"))?))
        }
        None => None,
    };
    Ok(max)
}

impl qobject::AppController {
    pub(super) fn control_volume(mut self: Pin<&mut Self>, node: String, value: Option<String>, hw: bool) -> Reply {
        let graph = self.graph_state()?;
        let n = self.resolve_node(&graph, &node)?;
        if !hw {
            let (current, muted) = self.volume_state(&n).ok_or_else(|| self.no_volume_reason(&n))?;
            let level = match value {
                None => return Ok((self.level_json(&n, current, muted), false)),
                Some(text) => parse_level(&text, current, self.volume_db_offset(&n))?,
            };
            self.as_mut().set_target_level(n.id, level);
            return Ok((self.level_json(&n, level, muted), true));
        }
        let current = n
            .hw_volume
            .as_ref()
            .map(|h| h.level as f64)
            .ok_or_else(|| format!("{} has no hardware volume", n.display_name()))?;
        match value {
            None => Ok((json!({ "node": n.display_name(), "id": n.id, "volume": current, "hw": true }), false)),
            Some(text) => {
                let level = parse_level(&text, current, self.volume_db_offset(&n))?;
                self.as_mut().set_node_hw_volume(n.id, level);
                Ok((json!({ "node": n.display_name(), "id": n.id, "volume": level, "hw": true }), true))
            }
        }
    }

    pub(super) fn control_mute(mut self: Pin<&mut Self>, node: String, state: zestbay_ctl::Switch, hw: bool) -> Reply {
        let graph = self.graph_state()?;
        let n = self.resolve_node(&graph, &node)?;
        if !hw {
            let (_, current) = self.volume_state(&n).ok_or_else(|| format!("{} can't be muted", n.display_name()))?;
            let muted = state.apply(current);
            self.as_mut().set_target_muted(n.id, muted);
            return Ok((json!({ "node": n.display_name(), "id": n.id, "muted": muted, "hw": false }), true));
        }
        let current = n
            .hw_volume
            .as_ref()
            .and_then(|h| h.mute)
            .ok_or_else(|| format!("{} can't be hardware-muted", n.display_name()))?;
        let muted = state.apply(current);
        self.as_mut().set_node_hw_mute(n.id, muted);
        Ok((json!({ "node": n.display_name(), "id": n.id, "muted": muted, "hw": true }), true))
    }

    pub(super) fn control_master(mut self: Pin<&mut Self>, value: Option<String>) -> Reply {
        let n = self.master_node().ok_or_else(|| self.no_master_reason())?;
        let (current, muted) = self.volume_state(&n).ok_or_else(|| self.no_master_reason())?;
        match value {
            None => Ok((self.level_json(&n, current, muted), false)),
            Some(text) => {
                let level = parse_level(&text, current, self.volume_db_offset(&n))?;
                self.as_mut().set_target_level(n.id, level);
                self.show_volume_osd(&n);
                Ok((self.level_json(&n, level, muted), true))
            }
        }
    }

    pub(super) fn control_master_mute(mut self: Pin<&mut Self>, state: zestbay_ctl::Switch) -> Reply {
        let n = self.master_node().ok_or_else(|| self.no_master_reason())?;
        let (level, current) = self.volume_state(&n).ok_or_else(|| self.no_master_reason())?;
        let muted = state.apply(current);
        self.as_mut().set_target_muted(n.id, muted);
        self.show_volume_osd(&n);
        Ok((self.level_json(&n, level, muted), true))
    }

    pub(super) fn control_master_target(mut self: Pin<&mut Self>, node: Option<String>, clear: bool) -> Reply {
        if clear {
            self.as_mut().set_master_key(None);
        } else if let Some(q) = node {
            let graph = self.graph_state()?;
            let n = self.resolve_node(&graph, &q)?;
            if self.volume_state(&n).is_none() {
                return Err(self.no_volume_reason(&n));
            }
            let key = self.volume_key(&n);
            self.as_mut().set_master_key(Some(key));
        }
        Ok((self.master_target_json(), clear))
    }

    fn level_json(&self, n: &Node, level: f64, muted: bool) -> Value {
        let key = self.volume_key(n);
        let mut v = json!({
            "node": self.volume_name(n),
            "id": n.id,
            "key": key,
            "volume": level,
            "db": db_json(level, self.volume_db_offset(n)),
            "muted": muted,
            "hw": false,
        });
        if let Some(s) = self.plugin_volume(n.id) {
            v["param"] = json!(if s.param.name.is_empty() { s.param.symbol.clone() } else { s.param.name.clone() });
        }
        v
    }

    pub(super) fn no_volume_reason(&self, n: &Node) -> String {
        if n.node_type == Some(NodeType::Plugin) {
            format!(
                "{} has no volume yet; pick one of its parameters with: zbctl plugin volume \"{}\" PARAM",
                self.volume_name(n),
                self.volume_name(n)
            )
        } else {
            format!("{} has no volume", n.display_name())
        }
    }

    fn no_master_reason(&self) -> String {
        match self.rust().volumes.master.as_deref() {
            Some(key) => format!("The master volume node ({key}) isn't here right now, or has no volume."),
            None => "No master volume: mark a node with zbctl master --set NODE, or set a default node.".into(),
        }
    }

    fn master_target_json(&self) -> Value {
        let explicit = self.rust().volumes.master.clone();
        let node = self.master_node();
        let state = node.as_ref().and_then(|n| self.volume_state(n));
        json!({
            "key": explicit,
            "fallback": explicit.is_none(),
            "node": node.as_ref().map(|n| self.volume_name(n)),
            "id": node.as_ref().map(|n| n.id),
            "volume": state.map(|s| s.0),
            "muted": state.map(|s| s.1),
        })
    }

    fn plugin_volume_json(&self, id: u64) -> Result<Value, String> {
        let info = self.plugin_info(id)?;
        let mut v = json!({ "plugin": info.display_name, "param": Value::Null });
        if let Some(node_id) = info.pw_node_id
            && let Some(s) = self.plugin_volume(node_id)
        {
            v["param"] = json!({
                "index": s.param.port_index,
                "symbol": s.param.symbol,
                "name": s.param.name,
                "scale": s.mapping.scale.as_str(),
                "value": s.param.value,
                "min": s.param.min,
                "max": s.param.max,
                "ceiling": s.mapping.ceiling,
                "top": vol::top_value(&s.param, s.mapping.scale, s.mapping.ceiling),
            });
            v["mute"] = json!(s.mapping.mute.as_str());
            v["muteSwitch"] = json!(s.mapping.mute_switch);
            if let Some(n) = self.rust().graph.as_ref().and_then(|g| g.get_node(node_id))
                && let Some((level, muted)) = self.volume_state(&n)
            {
                v["volume"] = json!(level);
                v["db"] = db_json(level, s.mapping.db_offset(&s.param).unwrap_or(0.0));
                v["muted"] = json!(muted);
            }
        } else if let Some(m) = self.rust().volumes.plugin(&info.stable_id) {
            v["param"] = json!({ "index": m.port_index, "symbol": m.symbol, "scale": m.scale.as_str() });
        }
        Ok(v)
    }

    pub(super) fn control_plugin_volume(
        mut self: Pin<&mut Self>,
        plugin: &str,
        param: Option<&str>,
        scale: Option<&str>,
        clear: bool,
        options: &zestbay_ctl::VolumeOptions,
    ) -> Reply {
        let id = self.resolve_plugin(plugin)?;
        let info = self.plugin_info(id)?;
        let mute = match options.mute.as_deref() {
            Some(text) => Some(vol::MuteMode::parse(text).ok_or_else(|| format!("\"{text}\" is not a mute mode: use lower, off or both"))?),
            None => None,
        };
        let switch = match options.mute_switch.as_deref() {
            Some("none") | Some("") => Some(None),
            Some(text) => Some(Some(find_param(&info, text)?.symbol.clone())),
            None => None,
        };
        let max = parse_ceiling(options)?;
        let scale = match scale {
            Some(text) => Some(
                vol::Scale::parse(text).ok_or_else(|| format!("\"{text}\" is not a scale: use db, gain or range"))?,
            ),
            None => None,
        };
        if clear {
            self.as_mut().map_plugin_volume(id, None, None)?;
            return Ok((self.plugin_volume_json(id)?, true));
        }
        let port = match param {
            Some(text) => Some(find_param(&info, text)?.port_index),
            None if scale.is_some() => Some(
                self.rust()
                    .volumes
                    .plugin(&info.stable_id)
                    .map(|m| m.find_param(&info.parameters).map(|p| p.port_index).unwrap_or(m.port_index))
                    .ok_or_else(|| format!("{} has no volume parameter yet; name one first", info.display_name))?,
            ),
            None => None,
        };
        let mut changed = false;
        if port.is_some() {
            self.as_mut().map_plugin_volume(id, port, scale)?;
            changed = true;
        }
        if let Some(max) = max {
            self.as_mut().set_plugin_volume_ceiling(id, max)?;
            changed = true;
        }
        if mute.is_some() || switch.is_some() {
            self.as_mut().set_plugin_volume_mute(id, mute, switch)?;
            changed = true;
        }
        Ok((self.plugin_volume_json(id)?, changed))
    }
}
