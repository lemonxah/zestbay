use super::*;
use rosc::OscType;
use std::net::SocketAddr;

mod plugins;
mod sessions;
mod volume;

impl qobject::AppController {
    pub(super) fn restart_osc(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().osc = None;
        let (enabled, port, all) = {
            let p = &self.rust().prefs;
            match crate::cli::options().osc {
                crate::cli::OscOverride::None => (p.osc_enabled, p.osc_port, p.osc_listen_all),
                crate::cli::OscOverride::Off => (false, p.osc_port, p.osc_listen_all),
                crate::cli::OscOverride::Port(port) => (true, port, p.osc_listen_all),
            }
        };
        if !enabled {
            return;
        }
        match crate::osc::OscServer::start(all, port) {
            Ok(server) => self.as_mut().rust_mut().osc = Some(server),
            Err(e) => {
                log::error!("OSC could not listen on port {port}: {e}");
                self.as_mut().error_occurred(QString::from(
                    format!("OSC could not listen on port {port}: {e}").as_str(),
                ));
            }
        }
    }

    pub(super) fn find_osc_plugin(&self, key: &str) -> Option<u64> {
        let want = crate::osc::slug(key);
        self.rust()
            .plugin_manager
            .as_ref()?
            .active_instances()
            .iter()
            .filter(|(_, i)| i.stable_id == key || crate::osc::slug(&i.display_name) == want)
            .map(|(id, _)| *id)
            .min()
    }

    pub(super) fn find_osc_node(&self, key: &str) -> Option<Node> {
        let want = crate::osc::slug(key);
        let graph = self.rust().graph.clone()?;
        let mut nodes: Vec<Node> = graph
            .get_all_nodes()
            .into_iter()
            .filter(|n| n.ready && self.volume_state(n).is_some())
            .collect();
        nodes.sort_by_key(|n| n.id);
        if let Ok(id) = key.parse::<u32>()
            && let Some(n) = nodes.iter().find(|n| n.id == id)
        {
            return Some(n.clone());
        }
        if let Some(n) = nodes.iter().find(|n| crate::osc::slug(&self.volume_key(n)) == want) {
            return Some(n.clone());
        }
        let rank = |n: &Node| match n.node_type {
            Some(NodeType::Sink) => 0,
            Some(NodeType::StreamOutput) => 1,
            Some(NodeType::Plugin) => 2,
            Some(NodeType::Duplex) => 3,
            Some(NodeType::Source) => 4,
            _ => 5,
        };
        nodes
            .into_iter()
            .filter(|n| crate::osc::slug(&self.volume_name(n)) == want || crate::osc::slug(n.display_name()) == want)
            .min_by_key(|n| (rank(n), n.id))
    }

    pub(super) fn poll_osc(mut self: Pin<&mut Self>) {
        let requests = match self.rust().osc.as_ref() {
            Some(server) => server.drain(),
            None => return,
        };
        if requests.is_empty() {
            return;
        }
        let mut changed = false;
        for req in requests {
            changed |= self.as_mut().handle_osc(req);
        }
        if changed {
            self.as_mut().graph_changed();
        }
    }

    pub(super) fn handle_osc(mut self: Pin<&mut Self>, req: crate::osc::OscRequest) -> bool {
        use crate::osc::OscAction;

        if self.rust().session_swap.is_some() && !matches!(req.action, OscAction::ListSessions) {
            log::debug!("OSC: ignored while the session is switching");
            return false;
        }
        let from = req.from;
        match req.action {
            OscAction::ListSessions => self.osc_list_sessions(from),
            OscAction::LoadSession { name } => self.as_mut().osc_load_session(from, name),
            OscAction::ListPlugins => self.osc_list_plugins(from),
            OscAction::ListParams { plugin } => self.osc_list_params(from, plugin),
            OscAction::Enable { plugin, enabled } => self.as_mut().osc_enable_plugin(plugin, enabled),
            OscAction::Bypass { plugin, bypassed } => self.as_mut().osc_bypass_plugin(plugin, bypassed),
            OscAction::Toggle { plugin } => self.as_mut().osc_toggle_plugin(plugin),
            OscAction::SubgraphBypass { subgraph, bypassed } => self.as_mut().osc_bypass_subgraph(subgraph, bypassed),
            OscAction::SubgraphEnable { subgraph, enabled } => self.as_mut().osc_enable_subgraph(subgraph, enabled),
            OscAction::ExtensionAction { extension, action } => match self.run_extension_action(&extension, &action) {
                Ok(_) => true,
                Err(e) => {
                    log::debug!("OSC: {e}");
                    false
                }
            },
            OscAction::Param {
                plugin,
                param,
                value,
                normalized,
            } => self.as_mut().osc_set_param(plugin, param, value, normalized),
            OscAction::ListNodes => self.osc_list_nodes(from),
            OscAction::NodeVolume { node, value } => self.as_mut().osc_node_volume(from, node, value),
            OscAction::NodeMute { node, muted } => self.as_mut().osc_node_mute(node, muted),
            OscAction::MasterVolume { value } => self.as_mut().osc_master_volume(from, value),
            OscAction::MasterStep { steps } => {
                self.as_mut().step_master(steps);
                true
            }
            OscAction::MasterMute { muted } => self.as_mut().osc_master_mute(muted),
            OscAction::Preset { plugin, name } => self.as_mut().osc_apply_preset(plugin, name),
            OscAction::Tempo { bpm: Some(bpm) } => {
                self.as_mut().set_tempo_bpm_value(bpm as f64);
                false
            }
            OscAction::Tempo { bpm: None } => {
                self.osc_reply_tempo(from);
                false
            }
            OscAction::TempoTap => {
                self.as_mut().tap_tempo_now();
                false
            }
        }
    }

    fn osc_reply_tempo(&self, to: SocketAddr) {
        let tempo = self.rust().tempo;
        let effective = match self.graph_meter() {
            Some(m) if tempo.follow_graph => m,
            _ => tempo.meter(),
        };
        self.osc_reply(
            to,
            "/zestbay/tempo",
            vec![
                OscType::Float(effective.bpm as f32),
                OscType::Int(effective.beats_per_bar as i32),
                OscType::Int(effective.beat_unit as i32),
            ],
        );
    }

    fn osc_reply(&self, to: SocketAddr, addr: &str, args: Vec<OscType>) {
        if let Some(server) = self.rust().osc.as_ref() {
            server.reply(to, addr, args);
        }
    }
}
