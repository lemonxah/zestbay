use std::collections::BTreeMap;

use serde_json::{Map, Value, json};

const FAMILIES: [&str; 4] = ["node", "plugin", "subgraph", "link"];
const VOLATILE_PLUGIN: [&str; 1] = ["overruns"];
const VOLATILE_STATUS: [&str; 8] =
    ["cpu", "nodes", "links", "plugins", "pluginsEnabled", "pluginsBypassed", "catalog", "uneven"];

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Snapshot {
    sets: [BTreeMap<String, Value>; 4],
    status: Map<String, Value>,
}

fn strip(mut v: Value, keys: &[&str]) -> Value {
    if let Some(obj) = v.as_object_mut() {
        for k in keys {
            obj.remove(*k);
        }
    }
    v
}

fn keyed(list: Value, volatile: &[&str]) -> BTreeMap<String, Value> {
    let Value::Array(items) = list else {
        return BTreeMap::new();
    };
    items
        .into_iter()
        .filter_map(|v| {
            let key = match &v["id"] {
                Value::String(s) => s.clone(),
                Value::Null => return None,
                other => other.to_string(),
            };
            Some((key, strip(v, volatile)))
        })
        .collect()
}

fn changed_keys(old: &Value, new: &Value) -> Vec<String> {
    let (Some(a), Some(b)) = (old.as_object(), new.as_object()) else {
        return Vec::new();
    };
    let mut keys: Vec<String> =
        b.iter().filter(|(k, v)| a.get(*k) != Some(*v)).map(|(k, _)| k.clone()).collect();
    keys.extend(a.keys().filter(|k| !b.contains_key(*k)).cloned());
    keys
}

impl Snapshot {
    pub fn new(nodes: Value, plugins: Value, subgraphs: Value, links: Value, status: Value) -> Self {
        let status = match strip(status, &VOLATILE_STATUS) {
            Value::Object(m) => m,
            _ => Map::new(),
        };
        Self {
            sets: [
                keyed(nodes, &[]),
                keyed(plugins, &VOLATILE_PLUGIN),
                keyed(subgraphs, &[]),
                keyed(links, &[]),
            ],
            status,
        }
    }
}

pub fn diff(old: &Snapshot, new: &Snapshot) -> Vec<Value> {
    let mut events = Vec::new();
    for (i, family) in FAMILIES.iter().enumerate() {
        for (key, v) in &new.sets[i] {
            if !old.sets[i].contains_key(key) {
                events.push(json!({ "event": format!("{family}-added"), *family: v }));
            }
        }
    }
    for (i, family) in FAMILIES.iter().enumerate() {
        for (key, v) in &new.sets[i] {
            if let Some(before) = old.sets[i].get(key)
                && before != v
            {
                events.push(json!({
                    "event": format!("{family}-changed"),
                    *family: v,
                    "changed": changed_keys(before, v),
                }));
            }
        }
    }
    for (i, family) in FAMILIES.iter().enumerate().rev() {
        for (key, v) in &old.sets[i] {
            if !new.sets[i].contains_key(key) {
                events.push(json!({ "event": format!("{family}-removed"), *family: v }));
            }
        }
    }
    if old.status != new.status {
        let before = Value::Object(old.status.clone());
        let after = Value::Object(new.status.clone());
        events.push(json!({
            "event": "status-changed",
            "changed": changed_keys(&before, &after),
            "status": after,
        }));
    }
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(nodes: Value, plugins: Value, links: Value, status: Value) -> Snapshot {
        Snapshot::new(nodes, plugins, json!([]), links, status)
    }

    #[test]
    fn nothing_changed_means_no_events() {
        let a = snap(json!([{"id": 1, "name": "A"}]), json!([]), json!([]), json!({"session": "x", "cpu": 1}));
        let b = snap(json!([{"id": 1, "name": "A"}]), json!([]), json!([]), json!({"session": "x", "cpu": 9}));
        assert!(diff(&a, &b).is_empty());
    }

    #[test]
    fn additions_changes_and_removals_in_order() {
        let a = snap(
            json!([{"id": 1, "name": "A"}, {"id": 2, "name": "B"}]),
            json!([{"id": 5, "name": "EQ", "bypassed": false, "overruns": 0}]),
            json!([{"id": 9, "output": {}, "input": {}}]),
            json!({"session": "x"}),
        );
        let b = snap(
            json!([{"id": 1, "name": "A2"}, {"id": 3, "name": "C"}]),
            json!([{"id": 5, "name": "EQ", "bypassed": true, "overruns": 4}]),
            json!([]),
            json!({"session": "y"}),
        );
        let events = diff(&a, &b);
        let names: Vec<&str> = events.iter().map(|e| e["event"].as_str().unwrap()).collect();
        assert_eq!(
            names,
            ["node-added", "node-changed", "plugin-changed", "link-removed", "node-removed", "status-changed"]
        );
        assert_eq!(events[0]["node"]["name"], "C");
        assert_eq!(events[1]["changed"], json!(["name"]));
        assert_eq!(events[2]["changed"], json!(["bypassed"]));
        assert!(events[2]["plugin"].get("overruns").is_none());
        assert_eq!(events[4]["node"]["name"], "B");
        assert_eq!(events[5]["changed"], json!(["session"]));
        assert_eq!(events[5]["status"]["session"], "y");
    }

    #[test]
    fn overrun_counts_alone_are_not_a_change() {
        let a = snap(json!([]), json!([{"id": 5, "overruns": 0}]), json!([]), json!({}));
        let b = snap(json!([]), json!([{"id": 5, "overruns": 3}]), json!([]), json!({}));
        assert!(diff(&a, &b).is_empty());
    }
}
