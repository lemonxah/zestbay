use super::*;

impl qobject::AppController {
    pub(super) fn control_tempo(
        mut self: Pin<&mut Self>,
        bpm: Option<String>,
        signature: Option<String>,
        follow: Option<zestbay_ctl::Switch>,
        tap: bool,
    ) -> Reply {
        if tap {
            self.as_mut().tap_tempo_now();
            return Ok((self.tempo_json(), false));
        }
        let mut tempo = self.rust().tempo;
        if let Some(text) = bpm {
            tempo.bpm = zestbay_ctl::parse_bpm(&text, tempo.bpm)?;
            if !(crate::tempo::MIN_BPM..=crate::tempo::MAX_BPM).contains(&tempo.bpm) {
                return Err(format!(
                    "The tempo must be between {} and {} BPM",
                    crate::tempo::MIN_BPM,
                    crate::tempo::MAX_BPM
                ));
            }
        }
        if let Some(text) = signature {
            let (beats_per_bar, beat_unit) = zestbay_ctl::parse_signature(&text)?;
            tempo.beats_per_bar = beats_per_bar;
            tempo.beat_unit = beat_unit;
        }
        if let Some(state) = follow {
            tempo.follow_graph = state.apply(tempo.follow_graph);
        }
        self.as_mut().apply_tempo(tempo, true);
        Ok((self.tempo_json(), false))
    }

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
                "tempo": self.tempo_json()["effective"].clone(),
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
