use super::*;

impl Sandbox {
    fn pipewire_nodes(&self) -> Vec<Value> {
        let output = self.command("pw-dump").output().expect("pw-dump must be installed");
        let objects: Value = serde_json::from_slice(&output.stdout).unwrap_or(Value::Null);
        objects.as_array().cloned().unwrap_or_default()
    }

    pub(crate) fn node_names(&self) -> BTreeSet<String> {
        self.pipewire_nodes()
            .iter()
            .filter(|o| o["type"].as_str().is_some_and(|t| t.ends_with(":Node")))
            .filter_map(|o| o["info"]["props"]["node.name"].as_str().map(String::from))
            .collect()
    }

    pub(crate) fn node_property(&self, name: &str, key: &str) -> Option<String> {
        self.pipewire_nodes()
            .iter()
            .filter(|o| o["type"].as_str().is_some_and(|t| t.ends_with(":Node")))
            .find(|o| o["info"]["props"]["node.name"] == name)
            .and_then(|o| match &o["info"]["props"][key] {
                Value::String(text) => Some(text.clone()),
                Value::Null => None,
                other => Some(other.to_string()),
            })
    }

    pub(crate) fn node_state(&self, name: &str) -> String {
        self.pipewire_nodes()
            .iter()
            .filter(|o| o["type"].as_str().is_some_and(|t| t.ends_with(":Node")))
            .find(|o| o["info"]["props"]["node.name"] == name)
            .and_then(|o| o["info"]["state"].as_str().map(String::from))
            .unwrap_or_default()
    }

    pub(crate) fn node_latency(&self, name: &str) -> Option<u64> {
        self.pipewire_nodes()
            .iter()
            .find(|o| o["info"]["props"]["node.name"] == name)
            .and_then(|o| o["info"]["params"]["ProcessLatency"][0]["rate"].as_u64())
    }

    pub(crate) fn host_pid(&self, name: &str) -> Option<u32> {
        let objects = self.pipewire_nodes();
        let client = objects
            .iter()
            .filter(|o| o["type"].as_str().is_some_and(|t| t.ends_with(":Node")))
            .find(|o| o["info"]["props"]["node.name"] == name)
            .and_then(|o| o["info"]["props"]["client.id"].as_u64())?;
        objects
            .iter()
            .find(|o| o["id"].as_u64() == Some(client))
            .and_then(|o| o["info"]["props"]["application.process.id"].as_u64())
            .map(|pid| pid as u32)
    }

    pub(crate) fn tool(&self, program: &str, args: &[&str], output: &str) -> Tool {
        let child = self
            .command(program)
            .args(args)
            .stdout(self.log_file(output))
            .stderr(self.log_file(output))
            .spawn()
            .unwrap_or_else(|error| panic!("{program} must be installed for this test: {error}"));
        Tool(child)
    }

    pub(crate) fn port(&self, direction: &str, prefix: &str) -> Option<String> {
        let output = self.command("pw-link").arg(direction).output().ok()?;
        String::from_utf8_lossy(&output.stdout)
            .lines()
            .map(str::trim)
            .find(|port| port.starts_with(prefix))
            .map(String::from)
    }

    pub(crate) fn link(&self, output: &str, input: &str) {
        let status = self.command("pw-link").args([output, input]).status().unwrap();
        assert!(status.success(), "could not link {output} to {input}");
    }
}

pub(crate) struct Tool(pub(crate) Child);

impl Drop for Tool {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
