use super::*;

mod auto_layout;

impl qobject::AppController {
    pub fn get_layout_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("layout.json", "{}"))
    }

    pub fn save_layout(self: Pin<&mut Self>, json: QString) {
        write_config_json_text("layout.json", &json.to_string());
    }

    pub fn get_hidden_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("hidden.json", "[]"))
    }

    pub fn save_hidden(self: Pin<&mut Self>, json: QString) {
        write_config_json_text("hidden.json", &json.to_string());
    }

    pub fn get_docked_meters_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("docked-meters.json", "{}"))
    }

    pub fn save_docked_meters(mut self: Pin<&mut Self>, json: QString) {
        let text = json.to_string();
        write_config_json_text("docked-meters.json", &text);
        self.as_mut().rust_mut().docked_meters = parse_docked_meters(&text);
        self.as_mut().rust_mut().rules_apply_pending = true;
    }

    pub fn get_pinned_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("pinned.json", "[]"))
    }

    pub fn save_pinned(self: Pin<&mut Self>, json: QString) {
        write_config_json_text("pinned.json", &json.to_string());
    }
}

impl qobject::AppController {
    pub fn get_node_styles_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("node-style.json", "{}"))
    }

    pub fn save_node_styles(self: Pin<&mut Self>, json: QString) {
        write_config_json_text("node-style.json", &json.to_string());
    }
}

impl qobject::AppController {
    pub fn get_window_geometry_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("window.json", "{}"))
    }

    pub fn save_window_geometry(self: Pin<&mut Self>, json: QString) {
        write_config_json_text("window.json", &json.to_string());
    }

    pub fn get_viewport_json(self: Pin<&mut Self>) -> QString {
        QString::from(&read_config_json_text("viewport.json", "{}"))
    }

    pub fn save_viewport(self: Pin<&mut Self>, json: QString) {
        write_config_json_text("viewport.json", &json.to_string());
    }
}

impl qobject::AppController {
    pub fn get_default_node(self: Pin<&mut Self>) -> QString {
        if let Some(ref key) = self.rust().default_node_key {
            return QString::from(key);
        }
        let path = config_path("default_node.txt");
        match std::fs::read_to_string(&path) {
            Ok(s) => QString::from(&s.trim().to_string()),
            Err(_) => QString::from(""),
        }
    }

    pub fn set_default_node(mut self: Pin<&mut Self>, layout_key: QString) {
        let key: String = layout_key.to_string();
        self.as_mut().rust_mut().default_node_key = Some(key.clone());
        let path = config_path("default_node.txt");
        if key.is_empty() {
            let _ = std::fs::remove_file(&path);
            log::info!("Cleared default node");
        } else if write_atomic(&path, key.as_bytes()).is_ok() {
            log::info!("Set default node: {}", key);
        }

        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            if key.is_empty() {
                patchbay.set_default_target(None);
            } else {
                let display_name = if let Some(pos) = key.find(':') {
                    key[pos + 1..].to_string()
                } else {
                    key.clone()
                };
                patchbay.set_default_target(Some(display_name));
            }
        }
    }
}
