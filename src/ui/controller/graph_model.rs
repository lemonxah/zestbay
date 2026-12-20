use super::*;

impl AppController {
    pub(super) fn refresh_cache(mut self: Pin<&mut Self>) {
        let (node_count, link_count, nodes) = {
            if let Some(ref graph) = self.rust().graph {
                let nodes = graph.get_all_nodes();
                let links = graph.get_all_links();
                (nodes.len() as i32, links.len() as i32, nodes)
            } else {
                (0, 0, Vec::new())
            }
        };

        let plugins = self
            .rust()
            .plugin_manager
            .as_ref()
            .map_or(0, |mgr| mgr.active_instances().len());
        self.as_mut().set_active_plugin_count(plugins as i32);
        self.as_mut().set_node_count(node_count);
        self.as_mut().set_link_count(link_count);
        self.as_mut().rust_mut().cached_nodes = nodes;
    }

    pub fn get_nodes_json(mut self: Pin<&mut Self>) -> String {
        if let Some(graph) = self.rust().graph.clone() {
            let nodes = graph.get_all_nodes();
            log::debug!(
                "get_nodes_json: {} nodes ({} ready)",
                nodes.len(),
                nodes.iter().filter(|n| n.ready).count()
            );

            self.as_mut().rust_mut().bridge_split.clear_ports();

            let members = self.member_nodes();
            self.as_mut()
                .rust_mut()
                .subgraphs
                .build_view(&graph, &nodes, &|s| members.get(s).copied());

            let mut json_nodes: Vec<serde_json::Value> = Vec::new();

            for n in nodes.iter().filter(|n| n.ready) {
                if !self.rust().subgraphs.vm.visible_real.contains(&n.id) {
                    continue;
                }
                if n.is_bridge {
                    self.as_mut()
                        .graph_json_bridge_nodes(&graph, n, &mut json_nodes);
                } else {
                    json_nodes.push(self.graph_json_plain_node(n));
                }
            }
            json_nodes.extend(self.view_nodes_json());

            let json = serde_json::to_string(&json_nodes).unwrap_or_default();
            String::from(&json)
        } else {
            String::from("[]")
        }
    }

    fn graph_json_bridge_nodes(
        mut self: Pin<&mut Self>,
        graph: &GraphState,
        n: &Node,
        json_nodes: &mut Vec<serde_json::Value>,
    ) {
        let groups = graph.get_bridge_port_groups(n.id);
        if groups.is_empty() {
            let mgr = self.rust().plugin_manager.as_ref();
            json_nodes.push(node_to_json(n, mgr));
        } else {
            for (group, device_name) in &groups {
                let val = self
                    .as_mut()
                    .graph_json_bridge_group_node(graph, n, group, device_name);
                json_nodes.push(val);
            }
        }
    }

    fn graph_json_bridge_group_node(
        mut self: Pin<&mut Self>,
        graph: &GraphState,
        n: &Node,
        group: &str,
        device_name: &str,
    ) -> serde_json::Value {
        let media_str = media_type_str(n.media_type);
        let vid = self
            .as_mut()
            .rust_mut()
            .bridge_split
            .get_or_create_virtual_id(n.id, group);

        let group_ports = graph.get_ports_for_bridge_group(n.id, group);
        for port in &group_ports {
            self.as_mut()
                .rust_mut()
                .bridge_split
                .register_port(port.id, vid);
        }

        let type_str = bridge_group_type_str(&group_ports);

        serde_json::json!({
            "id": vid,
            "name": device_name,
            "type": type_str,
            "mediaType": media_str,
            "isVirtual": n.is_virtual,
            "isJack": n.is_jack,
            "layoutKey": format!("MidiBridge:{}", device_name),
            "ready": true,
        })
    }

    fn graph_json_plain_node(&self, n: &Node) -> serde_json::Value {
        let mgr = self.rust().plugin_manager.as_ref();
        let mut val = node_to_json(n, mgr);
        if val.get("hwVolume").is_some()
            && let Some(key) = val["layoutKey"].as_str()
            && self.rust().prefs.hidden_hw_volume.iter().any(|k| k == key)
            && let Some(obj) = val.as_object_mut()
        {
            obj.remove("hwVolume");
            obj.remove("hwDb");
            obj.remove("hwMuted");
            obj.insert("hwHidden".into(), serde_json::json!(true));
        }
        if let Some(&out_id) = self.rust().subgraphs.vm.loopbacks.get(&n.id) {
            val["outNodeId"] = serde_json::json!(out_id);
        }
        if val.get("pluginBypassed").is_some()
            && let Some(id) = self.find_instance_id_for_node(n.id)
            && let Some(info) = self.rust().plugin_manager.as_ref().and_then(|m| m.get_instance(id))
        {
            if self.rust().subgraphs.bypasses(&info.stable_id) {
                val["subgraphBypassed"] = serde_json::json!(true);
            }
            if self.rust().subgraphs.stops(&info.stable_id) {
                val["subgraphOff"] = serde_json::json!(true);
            }
        }
        self.decorate_volume(n, &mut val);
        val
    }

    pub fn get_links_json(self: Pin<&mut Self>) -> String {
        if let Some(ref graph) = self.rust().graph {
            let links = graph.get_all_links();
            let json_links: Vec<serde_json::Value> = links
                .iter()
                .filter_map(|l| {
                    let out_node = self.view_node_for(l.output_port_id, l.output_node_id)?;
                    let in_node = self.view_node_for(l.input_port_id, l.input_node_id)?;
                    Some(serde_json::json!({
                        "id": l.id,
                        "outputNodeId": out_node,
                        "outputPortId": l.output_port_id,
                        "inputNodeId": in_node,
                        "inputPortId": l.input_port_id,
                        "active": l.active,
                    }))
                })
                .collect();
            let json = serde_json::to_string(&json_links).unwrap_or_default();
            String::from(&json)
        } else {
            String::from("[]")
        }
    }

    pub fn get_ports_json(self: Pin<&mut Self>, node_id: u32) -> String {
        log::debug!("get_ports_json: node_id={}", node_id);
        if let Some(ref graph) = self.rust().graph {
            let ports = self.graph_json_ports_of(graph, node_id);

            let json_ports: Vec<serde_json::Value> = ports
                .iter()
                .map(|p| self.graph_json_port(node_id, p))
                .collect();
            let json = serde_json::to_string(&json_ports).unwrap_or_default();
            String::from(&json)
        } else {
            String::from("[]")
        }
    }

    fn graph_json_ports_of(&self, graph: &GraphState, node_id: u32) -> Vec<Port> {
        if let Some(vn) = self.rust().subgraphs.vm.nodes.get(&node_id) {
            vn.ports.clone()
        } else if let Some((real_node_id, group)) = self
            .rust()
            .bridge_split
            .resolve_virtual_node(node_id)
            .cloned()
        {
            graph.get_ports_for_bridge_group(real_node_id, &group)
        } else {
            graph.get_ports_for_node(node_id)
        }
    }

    fn graph_json_port(&self, node_id: u32, p: &Port) -> serde_json::Value {
        let media_str = media_type_str(p.media_type);
        let display_name = if self.rust().subgraphs.vm.nodes.contains_key(&node_id) {
            p.display_name().to_string()
        } else {
            port_ui_name(p, self.rust().bridge_split.is_virtual_id(node_id))
        };
        let display_name = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| {
                m.active_instances()
                    .values()
                    .find(|i| i.pw_node_id == Some(p.node_id))
            })
            .and_then(|i| {
                crate::lv2::atom_state::port_label(&i.plugin_uri, &i.lv2_state, &p.name)
            })
            .unwrap_or(display_name);
        let sort_name = display_name.clone();
        let display_name = self
            .rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| {
                m.active_instances()
                    .values()
                    .find(|i| i.pw_node_id == Some(p.node_id))
            })
            .and_then(|i| i.port_names.get(&p.name).cloned())
            .unwrap_or(display_name);
        serde_json::json!({
            "id": p.id,
            "name": display_name,
            "sortName": sort_name,
            "direction": format!("{:?}", p.direction),
            "nodeId": node_id,
            "mediaType": media_str,
        })
    }
}

fn media_type_str(media_type: Option<crate::pipewire::MediaType>) -> &'static str {
    match media_type {
        Some(crate::pipewire::MediaType::Audio) => "Audio",
        Some(crate::pipewire::MediaType::Video) => "Video",
        Some(crate::pipewire::MediaType::Midi) => "Midi",
        None => "Unknown",
    }
}

fn bridge_group_type_str(group_ports: &[Port]) -> &'static str {
    let has_inputs = group_ports
        .iter()
        .any(|p| p.direction == PortDirection::Input);
    let has_outputs = group_ports
        .iter()
        .any(|p| p.direction == PortDirection::Output);
    if has_inputs && has_outputs {
        "Duplex"
    } else if has_outputs {
        "Source"
    } else if has_inputs {
        "Sink"
    } else {
        "Duplex"
    }
}

pub(super) fn sort_ports_for_layout(ports: &mut [Port], bridge_sub_node: bool) {
    ports.sort_by(|a, b| {
        let am = a.media_type != Some(crate::pipewire::MediaType::Midi);
        let bm = b.media_type != Some(crate::pipewire::MediaType::Midi);
        am.cmp(&bm)
            .then_with(|| {
                crate::pipewire::state::natural_cmp(
                    &port_ui_name(a, bridge_sub_node),
                    &port_ui_name(b, bridge_sub_node),
                )
            })
            .then_with(|| a.id.cmp(&b.id))
    });
}

pub(super) fn port_ui_name(p: &Port, bridge_sub_node: bool) -> String {
    if bridge_sub_node
        && let Some(ref alias) = p.port_alias
        && let Some(colon_pos) = alias.find(':')
    {
        return alias[colon_pos + 1..].trim().to_string();
    }
    p.display_name().to_string()
}
pub(super) fn parse_node_type(s: &str) -> Option<NodeType> {
    match s {
        "Sink" => Some(NodeType::Sink),
        "Source" => Some(NodeType::Source),
        "App Out" | "StreamOutput" => Some(NodeType::StreamOutput),
        "App In" | "StreamInput" => Some(NodeType::StreamInput),
        "Duplex" => Some(NodeType::Duplex),
        "Plugin" | "Lv2Plugin" => Some(NodeType::Plugin),
        _ => None,
    }
}

pub(super) fn node_to_json(
    n: &Node,
    plugin_manager: Option<&crate::plugin::manager::PluginManager>,
) -> serde_json::Value {
    let type_str = node_type_str(n);
    let media_str = media_type_str(n.media_type);

    let mut val = serde_json::json!({
        "id": n.id,
        "name": n.display_name(),
        "type": type_str,
        "mediaType": media_str,
        "isVirtual": n.is_virtual,
        "isJack": n.is_jack,
        "layoutKey": layout_key(n, plugin_manager),
        "ready": n.ready,
    });

    if let Some(ref vdev) = n.vdev_id {
        val["vdevId"] = serde_json::json!(vdev);
    }

    if let Some(ref v) = n.volume {
        val["volume"] = serde_json::json!(v.level());
        val["muted"] = serde_json::json!(v.mute);
    }

    if let Some(device_id) = n.device_id {
        val["deviceId"] = serde_json::json!(device_id);
    }

    if let Some(ref hw) = n.hw_volume {
        val["hwVolume"] = serde_json::json!(hw.level);
        if let Some(db) = hw.db {
            val["hwDb"] = serde_json::json!(db);
        }
        if let Some(m) = hw.mute {
            val["hwMuted"] = serde_json::json!(m);
        }
    }

    if !n.media_name.is_empty() && n.media_name != n.display_name() {
        val["mediaName"] = serde_json::json!(n.media_name);
    }

    add_plugin_fields(&mut val, n, plugin_manager);

    val
}

fn add_plugin_fields(
    val: &mut serde_json::Value,
    n: &Node,
    plugin_manager: Option<&crate::plugin::manager::PluginManager>,
) {
    if n.node_type == Some(NodeType::Plugin)
        && let Some(mgr) = plugin_manager
        && let Some(instance) = mgr
            .active_instances()
            .values()
            .find(|inst| inst.pw_node_id == Some(n.id))
    {
        let format_str = instance.format.as_str();
        let has_ui = mgr
            .find_plugin_with_format(&instance.plugin_uri, instance.format)
            .or(instance.scan_info.as_ref())
            .map(|p| p.has_ui)
            .unwrap_or(false);

        val["pluginFormat"] = serde_json::json!(format_str);
        val["pluginHasUi"] = serde_json::json!(has_ui);
        if let Some(channels) = crate::ladspa::builtin::meter_channels(&instance.plugin_uri) {
            val["meterChannels"] = serde_json::json!(channels);
        }
        val["pluginBypassed"] = serde_json::json!(instance.bypassed);
        val["pluginEnabled"] = serde_json::json!(instance.enabled);
    }
}

pub(super) fn layout_key(
    node: &Node,
    plugin_manager: Option<&crate::plugin::manager::PluginManager>,
) -> String {
    let prefix = match node.node_type {
        Some(NodeType::Sink) => "Sink".to_string(),
        Some(NodeType::Source) => "Source".to_string(),
        Some(NodeType::StreamOutput) => "StreamOut".to_string(),
        Some(NodeType::StreamInput) => "StreamIn".to_string(),
        Some(NodeType::Duplex) => "Duplex".to_string(),
        Some(NodeType::Plugin) => {
            if let Some(mgr) = plugin_manager {
                mgr.active_instances()
                    .values()
                    .find(|inst| inst.pw_node_id == Some(node.id))
                    .map(|inst| inst.format.as_str().to_string())
                    .unwrap_or_else(|| "Plugin".to_string())
            } else {
                "Plugin".to_string()
            }
        }
        None => "Unknown".to_string(),
    };
    format!("{}:{}", prefix, node.display_name())
}

pub(super) fn node_type_str(n: &Node) -> &'static str {
    match n.node_type {
        Some(NodeType::Sink) => "Sink",
        Some(NodeType::Source) => "Source",
        Some(NodeType::StreamOutput) => "StreamOutput",
        Some(NodeType::StreamInput) => "StreamInput",
        Some(NodeType::Duplex) => "Duplex",
        Some(NodeType::Plugin) => "Plugin",
        None => "Unknown",
    }
}

pub(super) fn add_ports_to_layout(
    ports: &[crate::pipewire::Port],
    node_id: u32,
    layout_ports: &mut Vec<(u32, u32, usize, bool)>,
) {
    let mut input_idx = 0usize;
    let mut output_idx = 0usize;
    for p in ports {
        let is_output = p.direction == crate::pipewire::PortDirection::Output;
        let port_index = if is_output {
            let idx = output_idx;
            output_idx += 1;
            idx
        } else {
            let idx = input_idx;
            input_idx += 1;
            idx
        };
        layout_ports.push((p.id, node_id, port_index, is_output));
    }
}

pub(super) fn saved_default_node() -> String {
    std::fs::read_to_string(config_path("default_node.txt")).map(|key| key.trim().to_string()).unwrap_or_default()
}
