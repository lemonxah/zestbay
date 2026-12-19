use super::*;

const TEMPLATE_DIR: &str = "subgraph_templates";

fn template_file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') { c } else { '_' })
        .collect();
    let stem = stem.trim().to_string();
    if stem.is_empty() { "subgraph".into() } else { stem }
}

impl AppController {
    pub fn duplicate_subgraph(mut self: Pin<&mut Self>, subgraph_id: String, x: f64, y: f64) -> String {
        let Some(def) = self.rust().subgraphs.find(&subgraph_id.to_string()).cloned() else {
            return String::default();
        };
        if self.plugins_persistable() {
            self.as_mut().collect_plugin_states_blocking(Duration::from_secs(2));
        }
        match self.build_template(&def, &def.name) {
            Some(tpl) => self.insert_template(tpl, def.parent.clone(), x, y),
            None => String::default(),
        }
    }

    pub fn save_subgraph_template(mut self: Pin<&mut Self>, subgraph_id: String, name: String) -> String {
        let Some(def) = self.rust().subgraphs.find(&subgraph_id.to_string()).cloned() else {
            return String::default();
        };
        let name = Some(name.to_string().trim().to_string()).filter(|n| !n.is_empty()).unwrap_or(def.name.clone());
        if self.plugins_persistable() {
            self.as_mut().collect_plugin_states_blocking(Duration::from_secs(2));
        }
        let Some(tpl) = self.build_template(&def, &name) else { return String::default() };
        let dir = config_path(TEMPLATE_DIR);
        if let Err(e) = std::fs::create_dir_all(&dir) {
            log::error!("Cannot create {}: {}", dir.display(), e);
            return String::default();
        }
        let stem = template_file_stem(&name);
        let file = (1..)
            .map(|i| if i == 1 { format!("{stem}.json") } else { format!("{stem} {i}.json") })
            .find(|f| !dir.join(f).exists())
            .unwrap_or_else(|| format!("{stem}.json"));
        let json = serde_json::to_string_pretty(&tpl).unwrap_or_default();
        match write_atomic(&dir.join(&file), json.as_bytes()) {
            Ok(()) => {
                log::info!("Saved subgraph template {}", file);
                self.as_mut().subgraphs_changed();
                String::from(&file)
            }
            Err(e) => {
                log::error!("Saving template {}: {}", file, e);
                String::default()
            }
        }
    }

    pub fn list_subgraph_templates_json(self: Pin<&mut Self>) -> String {
        let dir = config_path(TEMPLATE_DIR);
        let mut list: Vec<serde_json::Value> = std::fs::read_dir(&dir)
            .map(|rd| {
                rd.flatten()
                    .filter_map(|entry| {
                        let file = entry.file_name().to_string_lossy().to_string();
                        if !file.ends_with(".json") {
                            return None;
                        }
                        let tpl: SubgraphTemplate =
                            serde_json::from_str(&std::fs::read_to_string(entry.path()).ok()?).ok()?;
                        Some(serde_json::json!({
                            "file": file,
                            "name": tpl.name,
                            "inputs": tpl.inputs,
                            "outputs": tpl.outputs,
                            "asSink": tpl.as_sink,
                            "asSource": tpl.as_source,
                            "plugins": tpl.plugin_names(),
                            "nestedCount": tpl.nested_count(),
                        }))
                    })
                    .collect()
            })
            .unwrap_or_default();
        list.sort_by_key(|v| v["name"].as_str().unwrap_or_default().to_lowercase());
        String::from(&serde_json::to_string(&list).unwrap_or_else(|_| "[]".into()))
    }

    pub fn insert_subgraph_template(self: Pin<&mut Self>, file: String, x: f64, y: f64) -> String {
        let file = file.to_string();
        if !is_plain_file_name(&file) {
            return String::default();
        }
        let path = config_path(TEMPLATE_DIR).join(&file);
        let tpl: Option<SubgraphTemplate> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok());
        let parent = self.rust().subgraphs.view.clone();
        match tpl {
            Some(tpl) => self.insert_template(tpl, parent, x, y),
            None => {
                log::error!("Cannot read subgraph template {}", path.display());
                String::default()
            }
        }
    }

    pub fn delete_subgraph_template(mut self: Pin<&mut Self>, file: String) {
        let file = file.to_string();
        if !is_plain_file_name(&file) {
            return;
        }
        let path = config_path(TEMPLATE_DIR).join(&file);
        if let Err(e) = std::fs::remove_file(&path) {
            log::error!("Deleting template {}: {}", path.display(), e);
        }
        self.as_mut().subgraphs_changed();
    }
}
