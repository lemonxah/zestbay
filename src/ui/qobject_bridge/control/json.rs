use super::*;

pub(super) fn media_label(m: Option<crate::pipewire::MediaType>) -> &'static str {
    match m {
        Some(crate::pipewire::MediaType::Audio) => "Audio",
        Some(crate::pipewire::MediaType::Video) => "Video",
        Some(crate::pipewire::MediaType::Midi) => "Midi",
        None => "Unknown",
    }
}

pub(super) fn type_label(t: Option<NodeType>) -> &'static str {
    match t {
        Some(NodeType::Sink) => "Sink",
        Some(NodeType::Source) => "Source",
        Some(NodeType::StreamOutput) => "StreamOutput",
        Some(NodeType::StreamInput) => "StreamInput",
        Some(NodeType::Duplex) => "Duplex",
        Some(NodeType::Plugin) => "Plugin",
        None => "Unknown",
    }
}

pub(super) fn direction_label(d: PortDirection) -> &'static str {
    if d == PortDirection::Output { "Output" } else { "Input" }
}

pub(super) fn port_label(p: &Port) -> String {
    p.port_alias
        .as_deref()
        .and_then(|a| a.split_once(':').map(|(_, rest)| rest.trim()))
        .filter(|_| p.channel.is_none())
        .map(str::to_string)
        .unwrap_or_else(|| p.display_name().to_string())
}

pub(super) fn db_json(level: f64, offset: f64) -> Value {
    let db = vol::level_to_db(level) + offset;
    if db.is_finite() { json!((db * 10.0).round() / 10.0) } else { Value::Null }
}

pub(super) fn param_json(p: &crate::plugin::ParameterValue) -> Value {
    json!({
        "index": p.port_index,
        "symbol": p.symbol,
        "name": p.name,
        "value": p.value,
        "min": p.min,
        "max": p.max,
        "default": p.default,
        "toggle": p.is_toggle,
    })
}

pub(super) fn output_json(p: &crate::plugin::ParameterValue) -> Value {
    let mut v = param_json(p);
    v["output"] = json!(true);
    v
}

impl qobject::AppController {
    pub(super) fn plugin_json(&self, id: u64, info: &crate::plugin::PluginInstanceInfo) -> Value {
        let preset = self
            .rust()
            .presets
            .selected_name(&info.stable_id, &info.plugin_uri)
            .unwrap_or("")
            .to_string();
        let alignment = self.rust().graph.as_ref().map(|g| g.alignment()).unwrap_or_default();
        let samples = |of: &std::collections::HashMap<u32, u32>| {
            info.pw_node_id.and_then(|node| of.get(&node).copied()).unwrap_or(0)
        };
        json!({
            "id": id,
            "key": crate::osc::slug(&info.display_name),
            "name": info.display_name,
            "stableId": info.stable_id,
            "uri": info.plugin_uri,
            "format": info.format.as_str(),
            "nodeId": info.pw_node_id,
            "enabled": info.enabled,
            "bypassed": info.bypassed,
            "subgraphBypassed": self.rust().subgraphs.bypasses(&info.stable_id),
            "subgraphOff": self.rust().subgraphs.stops(&info.stable_id),
            "state": if info.active { info.run_state.as_str() } else { "not loaded" },
            "preset": preset,
            "overruns": crate::plugin::cpu_stats::global_cpu_tracker().overruns(id),
            "latency": samples(&alignment.latency),
            "delay": samples(&alignment.delay),
            "rate": alignment.rate,
        })
    }

    pub(super) fn node_json(&self, n: &Node, default_key: &str) -> Value {
        let key = self.node_key(n);
        let mut v = json!({
            "id": n.id,
            "name": n.display_name(),
            "pwName": n.name,
            "key": key,
            "type": type_label(n.node_type),
            "media": media_label(n.media_type),
            "virtual": n.is_virtual,
            "default": !default_key.is_empty() && key == default_key,
        });
        if let Some((level, muted)) = self.volume_state(n) {
            v["volume"] = json!(level);
            v["muted"] = json!(muted);
        }
        let vkey = self.volume_key(n);
        if self.rust().volumes.is_master(&vkey) {
            v["master"] = json!(true);
        }
        if self.rust().volumes.in_tray(&vkey) {
            v["tray"] = json!(true);
        }
        if let Some(ref hw) = n.hw_volume {
            v["hwVolume"] = json!(hw.level);
            if let Some(db) = hw.db {
                v["hwDb"] = json!(db);
            }
            if let Some(m) = hw.mute {
                v["hwMuted"] = json!(m);
            }
        }
        if !n.media_name.is_empty() && n.media_name != n.display_name() {
            v["mediaName"] = json!(n.media_name);
        }
        if let Some(ref vdev) = n.vdev_id {
            v["vdevId"] = json!(vdev);
        }
        v
    }

    pub(super) fn port_ref(&self, graph: &GraphState, port_id: u32) -> Value {
        match graph.get_port(port_id) {
            Some(p) => {
                let node = graph.get_node(p.node_id);
                json!({
                    "portId": p.id,
                    "port": port_label(&p),
                    "nodeId": p.node_id,
                    "node": node.as_ref().map(|n| n.display_name().to_string()).unwrap_or_default(),
                })
            }
            None => json!({ "portId": port_id }),
        }
    }

    pub(super) fn link_json(&self, graph: &GraphState, l: &crate::pipewire::Link) -> Value {
        json!({
            "id": l.id,
            "active": l.active,
            "output": self.port_ref(graph, l.output_port_id),
            "input": self.port_ref(graph, l.input_port_id),
        })
    }

    pub(super) fn json_call(text: QString) -> Value {
        serde_json::from_str(&text.to_string()).unwrap_or(Value::Null)
    }
}
