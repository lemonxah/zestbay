use super::*;
use serde_json::{Value, json};
use crate::volume::{self as vol, parse_level};
use zestbay_ctl::{PluginAction, Request, Response, VdevKind, WindowAction};

mod app;
mod extensions;
mod graph;
mod json;
mod plugins;
mod resolve;
mod rules;
mod sessions;
mod subgraphs;
mod tray;
mod volume;

use json::*;
use resolve::*;

type Reply = Result<(Value, bool), String>;

impl AppController {
    pub(super) fn start_control(mut self: Pin<&mut Self>) {
        let path = zestbay_ctl::socket_path(Some(&crate::session::root_dir()));
        match crate::control::ControlServer::start(&path) {
            Ok(server) => self.as_mut().rust_mut().control = Some(server),
            Err(e) => log::warn!("zbctl control socket unavailable at {}: {e}", path.display()),
        }
        self.as_mut().start_extensions();
    }

    pub(super) fn poll_control(mut self: Pin<&mut Self>) {
        let (pending, closed) = match self.rust().control.as_ref() {
            Some(server) => (server.drain(), server.take_closed()),
            None => return,
        };
        self.as_mut().extension_connections_closed(closed);
        let mut quit = false;
        let mut changed = false;
        for item in pending {
            let writes = !item.request.is_read_only() && !item.request.is_extension_setup();
            let busy = self.rust().session_swap.is_some() && writes;
            let wants_quit = matches!(item.request, Request::Quit | Request::Restart);
            let result = if busy {
                Err("ZestBay is switching sessions; try again in a moment.".to_string())
            } else if writes && let Some(name) = self.read_only_extension(item.conn) {
                Err(format!(
                    "{name} can only read: its extension.json does not ask for the \"control\" permission."
                ))
            } else {
                self.as_mut().handle_control(item.request.clone(), item.conn)
            };
            match result {
                Ok((data, did_change)) => {
                    changed |= did_change;
                    quit |= wants_quit;
                    item.respond(Response::ok(data));
                }
                Err(e) => item.respond(Response::err(e)),
            }
        }
        if changed {
            self.as_mut().graph_changed();
        }
        if quit {
            self.as_mut().rust_mut().control = None;
            self.as_mut().request_quit();
            return;
        }
        self.as_mut().supervise_extensions();
        self.as_mut().publish_extension_events();
    }

    pub(super) fn handle_control(mut self: Pin<&mut Self>, request: Request, conn: crate::control::ConnId) -> Reply {
        match request {
            Request::Ping => Ok((json!({ "version": env!("CARGO_PKG_VERSION") }), false)),
            Request::Status => self.as_mut().control_status(),
            Request::Nodes => self.as_mut().control_nodes(),
            Request::Node { node } => self.as_mut().control_node(node),
            Request::Links => self.control_links(),
            Request::Connect { output, input } => self.as_mut().control_connect(&output, &input),
            Request::Disconnect { from, to } => self.as_mut().control_disconnect(&from, to.as_deref()),
            Request::Volume { node, value, hw } => self.as_mut().control_volume(node, value, hw),
            Request::Mute { node, state, hw } => self.as_mut().control_mute(node, state, hw),
            Request::Master { value } => self.as_mut().control_master(value),
            Request::MasterMute { state } => self.as_mut().control_master_mute(state),
            Request::MasterTarget { node, clear } => self.as_mut().control_master_target(node, clear),
            Request::Tempo { bpm, signature, follow, tap } => {
                self.as_mut().control_tempo(bpm, signature, follow, tap)
            }
            Request::PluginVolume { plugin, param, scale, clear, options } => {
                self.as_mut().control_plugin_volume(&plugin, param.as_deref(), scale.as_deref(), clear, &options)
            }
            Request::Tray { node, state, look } => self.as_mut().control_tray(node.as_deref(), state, &look),
            Request::Default { node, clear } => self.as_mut().control_default(node, clear),
            Request::Plugins => self.control_plugins(),
            Request::Catalog { query, format } => self.control_catalog(query, format),
            Request::Rescan => self.as_mut().control_rescan(),
            Request::PluginShow { plugin } => self.as_mut().control_plugin_show(plugin),
            Request::PluginAdd { query, format } => self.as_mut().control_add_plugin(&query, format.as_deref()),
            Request::PluginRemove { plugin } => self.as_mut().control_plugin_remove(plugin),
            Request::PluginState { plugin, action } => self.as_mut().control_plugin_state(plugin, action),
            Request::PluginUi { plugin } => self.as_mut().control_plugin_ui(plugin),
            Request::PluginLearn { plugin: Some(plugin), param: Some(param) } => {
                self.as_mut().control_plugin_learn(plugin, param)
            }
            Request::PluginLearn { .. } => self.as_mut().control_cancel_learn(),
            Request::Params { plugin } => self.control_params(plugin),
            Request::Param { plugin, param, value } => self.as_mut().control_param(plugin, param, value),
            Request::Presets { plugin } => self.as_mut().control_presets(plugin),
            Request::PresetLoad { plugin, name } => self.as_mut().control_preset_load(plugin, name),
            Request::PresetSave { plugin, name } => self.as_mut().control_preset_save(plugin, name),
            Request::Rules => self.as_mut().control_rules(),
            Request::RulesSet { state } => self.as_mut().control_rules_set(state),
            Request::Exclusive { state } => self.as_mut().control_exclusive(state),
            Request::RulesApply => self.as_mut().control_rules_apply(),
            Request::RulesSnapshot => self.as_mut().control_rules_snapshot(),
            Request::RuleSet { id, state } => self.as_mut().control_rule_set(id, state),
            Request::RuleRemove { id } => self.as_mut().control_rule_remove(id),
            Request::Sessions => Self::control_sessions(),
            Request::SessionSwitch { name } => self.as_mut().control_session_switch(name),
            Request::SessionCreate { name } => self.as_mut().control_session_create(name),
            Request::SessionRename { name, new_name } => self.as_mut().control_session_rename(name, new_name),
            Request::SessionDuplicate { name, new_name } => self.as_mut().control_session_duplicate(name, new_name),
            Request::SessionDelete { name } => self.as_mut().control_session_delete(name),
            Request::Subgraphs => self.control_subgraphs(),
            Request::SubgraphBypass { subgraph, state } => self.as_mut().control_subgraph_bypass(subgraph, state),
            Request::SubgraphOff { subgraph, state } => self.as_mut().control_subgraph_off(subgraph, state),
            Request::Vdevs => self.control_vdevs(),
            Request::VdevAdd { name, kind, channels } => self.as_mut().control_vdev_add(name, kind, channels),
            Request::VdevSet { vdev, name, channels } => self.as_mut().control_vdev_set(vdev, name, channels),
            Request::VdevRemove { vdev } => self.as_mut().control_vdev_remove(vdev),
            Request::Window { action } => self.as_mut().control_window(action),
            Request::Quit => Ok((json!({ "quitting": true }), false)),
            Request::Restart => self.control_restart(),
            Request::Subscribe { events } => self.control_subscribe(conn, events),
            Request::Hello { extension, protocol } => self.as_mut().control_hello(conn, &extension, protocol),
            Request::ExtensionMenu { items, inline } => self.as_mut().control_extension_menu(conn, items, inline),
            Request::ExtensionNodeMenu { items } => self.as_mut().control_extension_node_menu(conn, items),
            Request::ExtensionActions { actions } => self.as_mut().control_extension_actions(conn, actions),
            Request::ExtensionCards { cards } => self.as_mut().control_extension_cards(conn, cards),
            Request::Extensions => self.as_mut().control_extensions(),
            Request::ExtensionSet { extension, state } => self.as_mut().control_extension_set(&extension, state),
            Request::ExtensionRestart { extension } => self.as_mut().control_extension_restart(&extension),
            Request::ExtensionRun { extension, action } => self.control_extension_run(&extension, &action),
            Request::ExtensionMarket { query, refresh } => self.as_mut().control_extension_market(query.as_deref(), refresh),
            Request::ExtensionInstall { extension } => self.as_mut().control_extension_install(&extension),
            Request::ExtensionUninstall { extension } => self.as_mut().control_extension_uninstall(&extension),
            Request::Notify { title, body } => self.control_notify(conn, &title, &body),
        }
    }
}
