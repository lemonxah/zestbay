use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Param {
    pub port_index: Option<u32>,
    pub label: String,
    pub value: Option<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub default: Option<f64>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ActivePlugin {
    pub stable_id: String,
    pub display_name: String,
    pub plugin_uri: String,
    pub format: String,
    pub off: bool,
    pub bypassed: bool,
    pub run_state: String,
    pub params: Vec<Param>,
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn float(v: &Value, key: &str) -> Option<f64> {
    match v.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
        Value::String(s) => Some(s.trim().parse().unwrap_or(f64::NAN)),
        _ => None,
    }
}

fn truthy(v: &Value, key: &str) -> bool {
    match v.get(key) {
        Some(Value::Bool(b)) => *b,
        Some(Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(Value::String(s)) => !s.is_empty(),
        Some(Value::Array(_)) | Some(Value::Object(_)) => true,
        _ => false,
    }
}

fn param(p: &Value) -> Param {
    let name = text(p, "name");
    Param {
        port_index: p.get("portIndex").and_then(Value::as_u64).map(|i| i as u32),
        label: if name.is_empty() { text(p, "symbol") } else { name },
        value: float(p, "value"),
        min: float(p, "min"),
        max: float(p, "max"),
        default: float(p, "default"),
    }
}

pub fn parse(json: &str) -> Vec<ActivePlugin> {
    let list: Vec<Value> = match serde_json::from_str(json) {
        Ok(list) => list,
        Err(_) => return Vec::new(),
    };
    list.iter()
        .map(|p| ActivePlugin {
            stable_id: text(p, "stableId"),
            display_name: text(p, "displayName"),
            plugin_uri: text(p, "pluginUri"),
            format: text(p, "format"),
            off: p.get("enabled") == Some(&Value::Bool(false)),
            bypassed: truthy(p, "bypassed"),
            run_state: text(p, "runState"),
            params: match p.get("parameters") {
                Some(Value::Array(items)) => items.iter().map(param).collect(),
                _ => Vec::new(),
            },
        })
        .collect()
}

pub fn index_of(list: &[ActivePlugin], stable_id: &str) -> Option<usize> {
    if stable_id.is_empty() {
        return None;
    }
    list.iter().position(|p| p.stable_id == stable_id)
}

pub fn format_value(v: Option<f64>) -> String {
    match v {
        None => String::new(),
        Some(v) if v.is_nan() => "NaN".into(),
        Some(v) if v.is_infinite() => if v > 0.0 { "Infinity" } else { "-Infinity" }.into(),
        Some(v) => {
            let s = format!("{v:.3}");
            if s == "-0.000" { "0.000".into() } else { s }
        }
    }
}

pub fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count}{}", if count == 1 { one } else { many })
}

impl ActivePlugin {
    pub fn status_line(&self) -> String {
        let state = if self.off {
            "Off"
        } else if self.bypassed {
            "Bypassed"
        } else {
            "Active"
        };
        format!("{state} \u{b7} {}", plural(self.params.len(), " param", " params"))
    }

    pub fn run_state_or_running(&self) -> &str {
        if self.run_state.is_empty() { "running" } else { &self.run_state }
    }

    pub fn start_label(&self) -> Option<&'static str> {
        match self.run_state_or_running() {
            "crash bypass" => Some("Run again"),
            "stopped" | "kept off" => Some("Start"),
            _ => None,
        }
    }

    pub fn run_state_badge(&self) -> Option<&str> {
        (!self.run_state.is_empty() && self.run_state != "running").then_some(self.run_state.as_str())
    }
}

impl Param {
    pub fn range(&self) -> (f64, f64) {
        (self.min.unwrap_or(0.0), self.max.unwrap_or(1.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const JSON: &str = r#"[
        {"instanceId":1,"stableId":"a","pluginUri":"urn:a","format":"LV2","displayName":"Comp","bypassed":false,"enabled":false,"runState":"running",
         "parameters":[{"portIndex":3,"symbol":"thr","name":"","value":-0.0,"min":-60,"max":0,"default":-20}]},
        {"stableId":"b","displayName":"Delay","bypassed":true,"runState":"crash bypass","parameters":[]},
        {"stableId":"c","displayName":"Gate","runState":"kept off"}
    ]"#;

    #[test]
    fn parses_active_plugins() {
        let list = parse(JSON);
        assert_eq!(list.len(), 3);
        assert!(list[0].off);
        assert_eq!(list[0].params[0].label, "thr");
        assert_eq!(list[0].params[0].port_index, Some(3));
        assert_eq!(list[0].params[0].range(), (-60.0, 0.0));
        assert_eq!(list[0].status_line(), "Off \u{b7} 1 param");
        assert_eq!(list[1].status_line(), "Bypassed \u{b7} 0 params");
        assert_eq!(list[2].status_line(), "Active \u{b7} 0 params");
        assert!(parse("oops").is_empty());
    }

    #[test]
    fn run_state_actions() {
        let list = parse(JSON);
        assert_eq!(list[0].start_label(), None);
        assert_eq!(list[0].run_state_badge(), None);
        assert_eq!(list[1].start_label(), Some("Run again"));
        assert_eq!(list[1].run_state_badge(), Some("crash bypass"));
        assert_eq!(list[2].start_label(), Some("Start"));
        let none = ActivePlugin::default();
        assert_eq!(none.start_label(), None);
        assert_eq!(none.run_state_badge(), None);
    }

    #[test]
    fn finds_by_stable_id() {
        let list = parse(JSON);
        assert_eq!(index_of(&list, "b"), Some(1));
        assert_eq!(index_of(&list, ""), None);
        assert_eq!(index_of(&list, "z"), None);
    }

    #[test]
    fn formats_values_like_to_fixed() {
        assert_eq!(format_value(None), "");
        assert_eq!(format_value(Some(-0.0)), "0.000");
        assert_eq!(format_value(Some(1.23456)), "1.235");
        assert_eq!(format_value(Some(-20.0)), "-20.000");
        assert_eq!(plural(1, " parameter", " parameters"), "1 parameter");
        assert_eq!(plural(2, " active plugin", " active plugins"), "2 active plugins");
    }
}
