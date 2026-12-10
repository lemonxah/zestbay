use super::*;

impl qobject::AppController {
    pub(super) fn control_status(mut self: Pin<&mut Self>) -> Reply {
        let (nodes, links) = match self.rust().graph.as_ref() {
            Some(g) => (
                g.get_all_nodes().iter().filter(|n| n.ready).count(),
                g.get_all_links().len(),
            ),
            None => (0, 0),
        };
        let (plugins, enabled, bypassed) = self
            .rust()
            .plugin_manager
            .as_ref()
            .map(|m| {
                let all = m.active_instances();
                (
                    all.len(),
                    all.values().filter(|i| i.enabled).count(),
                    all.values().filter(|i| i.bypassed).count(),
                )
            })
            .unwrap_or((0, 0, 0));
        let default_key = self.default_key();
        let uneven: Vec<Value> = match self.rust().graph.as_ref() {
            Some(graph) => {
                let alignment = graph.alignment();
                let place = |(node, samples): (&u32, &u32)| {
                    let name = graph.get_node(*node)?.display_name().to_string();
                    Some(json!({ "node": name, "samples": samples, "rate": alignment.rate }))
                };
                alignment.uneven.iter().filter_map(place).collect()
            }
            None => Vec::new(),
        };
        Ok((
            json!({
                "uneven": uneven,
                "version": env!("CARGO_PKG_VERSION"),
                "session": crate::session::current_name(),
                "sessionPath": crate::session::dir().to_string_lossy(),
                "configDir": crate::session::root_dir().to_string_lossy(),
                "rulesEnabled": self.rust().patchbay_enabled,
                "exclusive": self.rust().patchbay_exclusive,
                "nodes": nodes,
                "links": links,
                "plugins": plugins,
                "pluginsEnabled": enabled,
                "pluginsBypassed": bypassed,
                "catalog": self.rust().plugin_manager.as_ref().map(|m| m.available_plugins().len()).unwrap_or(0),
                "scanning": self.rust().plugins_scanning || self.rust().plugins_rescanning,
                "cpu": self.rust().cpu_history.last().copied().unwrap_or(0.0),
                "defaultNode": if default_key.is_empty() { Value::Null } else { json!(default_key) },
                "windowVisible": self.rust().window_shown,
                "readOnly": crate::session::read_only(),
                "osc": self.rust().osc.is_some(),
                "switchingSession": self.rust().session_swap.is_some(),
                "sessionManager": self.session_manager_name(),
                "nsmClientId": crate::nsm::get().map(|n| n.client_id.clone()),
            }),
            false,
        ))
    }

    pub(super) fn control_window(mut self: Pin<&mut Self>, action: WindowAction) -> Reply {
        let show = match action {
            WindowAction::Show => true,
            WindowAction::Hide => false,
            WindowAction::Toggle => !self.rust().window_shown,
        };
        if let Some(ref tray) = self.rust().tray_state {
            tray.window_visible.store(show, std::sync::atomic::Ordering::Release);
            tray.refresh();
        }
        if show {
            self.as_mut().show_window_requested();
        } else {
            self.as_mut().hide_window_requested();
        }
        Ok((json!({ "visible": show }), false))
    }

    pub(super) fn control_restart(&self) -> Reply {
        if let Some(manager) = self.session_manager_name() {
            return Err(format!("ZestBay was started by {manager}; restart it from there."));
        }
        let name = crate::session::current_name();
        crate::restart::spawn_replacement(
            name.as_deref(),
            &crate::session::dir(),
            !self.rust().window_shown,
        )
        .map_err(|e| format!("Could not start a new ZestBay: {e}"))?;
        Ok((json!({ "restarting": true }), false))
    }
}
