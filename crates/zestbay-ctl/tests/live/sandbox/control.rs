use super::*;

impl Sandbox {
    pub(crate) fn socket(&self) -> PathBuf {
        self.root.join("run/zestbay/control.sock")
    }

    pub(crate) fn try_call(&self, request: Request) -> Result<Value, String> {
        match zestbay_ctl::call(&self.socket(), &request, Duration::from_secs(5)) {
            Ok(response) if response.ok => Ok(response.data),
            Ok(response) => Err(response.error.unwrap_or_default()),
            Err(error) => Err(format!("{error:?}")),
        }
    }

    pub(crate) fn call(&self, request: Request) -> Value {
        let shown = format!("{request:?}");
        match self.try_call(request) {
            Ok(data) => data,
            Err(error) => self.fail(&format!("{shown} failed: {error}")),
        }
    }

    pub(crate) fn plugins(&self) -> Vec<Value> {
        self.try_call(Request::Plugins)
            .ok()
            .and_then(|v| v.as_array().cloned())
            .unwrap_or_default()
    }

    pub(crate) fn plugin(&self, name: &str) -> Option<Value> {
        self.plugins().into_iter().find(|p| p["name"] == name)
    }

    pub(crate) fn state(&self, name: &str) -> String {
        self.plugin(name)
            .and_then(|p| p["state"].as_str().map(String::from))
            .unwrap_or_default()
    }

    pub(crate) fn node_id(&self, name: &str) -> Option<u64> {
        self.plugin(name).and_then(|p| p["nodeId"].as_u64())
    }

    pub(crate) fn up(&self, name: &str) -> bool {
        self.state(name) == "running" && self.node_id(name).is_some()
    }

    pub(crate) fn overruns(&self, name: &str) -> u64 {
        self.plugin(name)
            .and_then(|p| p["overruns"].as_u64())
            .unwrap_or(0)
    }

    pub(crate) fn set_param(&self, plugin: &str, param: &str, value: &str) {
        self.call(Request::Param {
            plugin: plugin.to_string(),
            param: param.to_string(),
            value: Some(value.to_string()),
        });
    }

    pub(crate) fn audio_wires(&self) -> BTreeSet<Wire> {
        let links = self.try_call(Request::Links).unwrap_or(Value::Null);
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        links
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                (
                    text(&l["output"]["node"]),
                    text(&l["output"]["port"]),
                    text(&l["input"]["node"]),
                    text(&l["input"]["port"]),
                )
            })
            .filter(|w| !w.1.contains("midi") && !w.3.contains("midi"))
            .collect()
    }

    pub(crate) fn saved_wires(&self) -> BTreeSet<Wire> {
        let path = self.root.join("config/zestbay/sessions/default/links.json");
        let saved: Value = fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str(&text).ok())
            .unwrap_or(Value::Null);
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        saved
            .as_array()
            .into_iter()
            .flatten()
            .map(|l| {
                (
                    text(&l["output_node_name"]),
                    text(&l["output_port_name"]),
                    text(&l["input_node_name"]),
                    text(&l["input_port_name"]),
                )
            })
            .filter(|w| !w.1.contains("midi") && !w.3.contains("midi"))
            .collect()
    }
}
