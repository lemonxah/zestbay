use super::*;

fn cfg_u32(cfg: &serde_json::Value, key: &str) -> Option<u32> {
    cfg.get(key)
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f.max(0.0) as u64)))
        .map(|v| (v as u32).min(sg::MAX_CHANNELS))
}

fn cfg_bool(cfg: &serde_json::Value, key: &str) -> Option<bool> {
    cfg.get(key).and_then(|v| v.as_bool())
}

fn cfg_name(cfg: &serde_json::Value) -> Option<String> {
    cfg.get("name")
        .and_then(|v| v.as_str())
        .map(|s| s.trim().replace(['"', '\\', '\n', '\r'], ""))
        .filter(|s| !s.is_empty())
}

impl qobject::AppController {
    pub(super) fn subgraph_def_from_config(
        &self,
        cfg: &serde_json::Value,
        plugins: &[(u32, String, String)],
    ) -> SubgraphDef {
        let parent = self.rust().subgraphs.view.clone();
        let device = |key: &str| parent.is_none() && cfg_bool(cfg, key).unwrap_or(false);
        let taken = self.subgraph_names(None);
        SubgraphDef {
            id: self.fresh_subgraph_id(&[]),
            name: sg::unique_name(&cfg_name(cfg).unwrap_or_else(|| "Chain".into()), &taken),
            inputs: cfg_u32(cfg, "inputs").unwrap_or(2),
            outputs: cfg_u32(cfg, "outputs").unwrap_or(2),
            midi_in: cfg_bool(cfg, "midiIn").unwrap_or(false),
            midi_out: cfg_bool(cfg, "midiOut").unwrap_or(false),
            as_sink: device("asSink"),
            as_source: device("asSource"),
            members: plugins.iter().map(|(_, s, _)| s.clone()).collect(),
            parent,
            bypassed: false,
            off: false,
            view: serde_json::Value::Null,
        }
    }

    pub(super) fn subgraph_def_with_config(&self, old: &SubgraphDef, cfg: &serde_json::Value) -> SubgraphDef {
        let mut new = old.clone();
        if let Some(name) = cfg_name(cfg)
            && name != old.name
        {
            new.name = sg::unique_name(&name, &self.subgraph_names(Some(&old.id)));
        }
        new.inputs = cfg_u32(cfg, "inputs").unwrap_or(new.inputs);
        new.outputs = cfg_u32(cfg, "outputs").unwrap_or(new.outputs);
        new.midi_in = cfg_bool(cfg, "midiIn").unwrap_or(new.midi_in);
        new.midi_out = cfg_bool(cfg, "midiOut").unwrap_or(new.midi_out);
        new.as_sink = old.parent.is_none() && cfg_bool(cfg, "asSink").unwrap_or(new.as_sink);
        new.as_source = old.parent.is_none() && cfg_bool(cfg, "asSource").unwrap_or(new.as_source);
        new
    }
}
