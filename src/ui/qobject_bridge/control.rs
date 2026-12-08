use super::*;
use serde_json::{Value, json};
use crate::volume::{self as vol, parse_level};
use zestbay_ctl::{PluginAction, Request, Response, VdevKind, WindowAction};

type Reply = Result<(Value, bool), String>;

enum Endpoint {
    Port(Port),
    Node(Node),
}

fn media_label(m: Option<crate::pipewire::MediaType>) -> &'static str {
    match m {
        Some(crate::pipewire::MediaType::Audio) => "Audio",
        Some(crate::pipewire::MediaType::Video) => "Video",
        Some(crate::pipewire::MediaType::Midi) => "Midi",
        None => "Unknown",
    }
}

fn type_label(t: Option<NodeType>) -> &'static str {
    match t {
        Some(NodeType::Sink) => "Sink",
        Some(NodeType::Source) => "Source",
        Some(NodeType::StreamOutput) => "StreamOutput",
        Some(NodeType::StreamInput) => "StreamInput",
        Some(NodeType::Duplex) => "Duplex",
        Some(NodeType::Plugin) => "Plugin",
        None => "Unknown",
    }
}

fn direction_label(d: PortDirection) -> &'static str {
    if d == PortDirection::Output { "Output" } else { "Input" }
}

fn port_label(p: &Port) -> String {
    p.port_alias
        .as_deref()
        .and_then(|a| a.split_once(':').map(|(_, rest)| rest.trim()))
        .filter(|_| p.channel.is_none())
        .map(str::to_string)
        .unwrap_or_else(|| p.display_name().to_string())
}

fn port_matches(p: &Port, want: &str) -> bool {
    let eq = |s: &str| s.eq_ignore_ascii_case(want);
    eq(&p.name)
        || p.channel.as_deref().is_some_and(eq)
        || eq(&port_label(p))
        || p.port_alias.as_deref().is_some_and(|a| {
            eq(a) || a.split_once(':').is_some_and(|(_, rest)| eq(rest.trim()))
        })
}

fn channel_rank(p: &Port) -> u32 {
    const ORDER: [&str; 12] = ["MONO", "FL", "FR", "FC", "LFE", "RL", "RR", "SL", "SR", "RC", "FLC", "FRC"];
    let name = p.channel.as_deref().unwrap_or(&p.name).to_ascii_uppercase();
    let tail = name.rsplit('_').next().unwrap_or(&name).to_string();
    if let Some(i) = ORDER.iter().position(|c| *c == tail) {
        return i as u32;
    }
    if let Some(n) = tail.strip_prefix("AUX").and_then(|n| n.parse::<u32>().ok()) {
        return 100 + n;
    }
    if let Ok(n) = tail.parse::<u32>() {
        return 1000 + n;
    }
    u32::MAX
}

fn sorted_ports(mut ports: Vec<Port>) -> Vec<Port> {
    ports.sort_by(|a, b| {
        a.physical_index
            .unwrap_or(u32::MAX)
            .cmp(&b.physical_index.unwrap_or(u32::MAX))
            .then(channel_rank(a).cmp(&channel_rank(b)))
            .then(a.name.cmp(&b.name))
            .then(a.id.cmp(&b.id))
    });
    ports
}

fn parse_param(text: &str, p: &crate::plugin::ParameterValue) -> Result<f32, String> {
    let t = text.trim();
    let lower = t.to_ascii_lowercase();
    let value = match lower.as_str() {
        "default" => p.default,
        "min" => p.min,
        "max" => p.max,
        "on" | "true" | "yes" => p.max,
        "off" | "false" | "no" => p.min,
        "toggle" => {
            if p.value > (p.min + p.max) / 2.0 {
                p.min
            } else {
                p.max
            }
        }
        _ => {
            let bad = || format!("\"{text}\" is not a value: use a number, =number, +n, -n, n%, +n%, -n%, min, max, default, on, off or toggle");
            let (sign, body) = match t.as_bytes().first() {
                Some(b'=') => (None, &t[1..]),
                Some(b'+') => (Some(1.0), &t[1..]),
                Some(b'-') => (Some(-1.0), &t[1..]),
                _ => (None, t),
            };
            if let Some(pct) = body.strip_suffix('%') {
                let n: f32 = pct.trim().parse().map_err(|_| bad())?;
                let span = (p.max - p.min) * n / 100.0;
                match sign {
                    Some(s) => p.value + s * span,
                    None => p.min + span,
                }
            } else {
                let n: f32 = body.trim().parse().map_err(|_| bad())?;
                match sign {
                    Some(s) if s > 0.0 => p.value + n,
                    Some(_) if p.min < 0.0 => -n,
                    Some(_) => p.value - n,
                    None => n,
                }
            }
        }
    };
    if !value.is_finite() {
        return Err(format!("\"{text}\" is not a value"));
    }
    Ok(value.max(p.min).min(p.max))
}

fn ambiguous(what: &str, query: &str, names: Vec<String>) -> String {
    let mut list = names;
    list.sort();
    list.truncate(12);
    format!(
        "\"{query}\" matches more than one {what}: {}. Use an id or a more exact name.",
        list.join(", ")
    )
}

fn pick<T: Clone>(
    what: &str,
    query: &str,
    tiers: Vec<Vec<T>>,
    label: impl Fn(&T) -> String,
) -> Result<T, String> {
    for tier in tiers {
        match tier.len() {
            0 => continue,
            1 => return Ok(tier[0].clone()),
            _ => return Err(ambiguous(what, query, tier.iter().map(&label).collect())),
        }
    }
    Err(format!("no {what} matches \"{query}\""))
}

impl qobject::AppController {
    pub(super) fn start_control(mut self: Pin<&mut Self>) {
        let path = zestbay_ctl::socket_path(Some(&crate::session::root_dir()));
        match crate::control::ControlServer::start(&path) {
            Ok(server) => self.as_mut().rust_mut().control = Some(server),
            Err(e) => log::warn!("zbctl control socket unavailable at {}: {e}", path.display()),
        }
    }

    pub(super) fn poll_control(mut self: Pin<&mut Self>) {
        let pending = match self.rust().control.as_ref() {
            Some(server) => server.drain(),
            None => return,
        };
        let mut quit = false;
        let mut changed = false;
        for item in pending {
            let busy = self.rust().session_swap.is_some() && !item.request.is_read_only();
            quit |= matches!(item.request, Request::Quit | Request::Restart);
            let result = if busy {
                Err("ZestBay is switching sessions; try again in a moment.".to_string())
            } else {
                self.as_mut().handle_control(item.request.clone())
            };
            match result {
                Ok((data, did_change)) => {
                    changed |= did_change;
                    item.respond(Response::ok(data));
                }
                Err(e) => {
                    quit = false;
                    item.respond(Response::err(e));
                }
            }
        }
        if changed {
            self.as_mut().graph_changed();
        }
        if quit {
            self.as_mut().rust_mut().control = None;
            self.as_mut().request_quit();
        }
    }

    fn graph_state(&self) -> Result<Arc<GraphState>, String> {
        self.rust()
            .graph
            .clone()
            .ok_or_else(|| "ZestBay is still starting up.".to_string())
    }

    fn node_key(&self, n: &Node) -> String {
        layout_key(n, self.rust().plugin_manager.as_ref())
    }

    fn resolve_node(&self, graph: &GraphState, query: &str) -> Result<Node, String> {
        self.resolve_node_for(graph, query, None)
    }

    fn resolve_node_for(&self, graph: &GraphState, query: &str, role: Option<PortDirection>) -> Result<Node, String> {
        let nodes: Vec<Node> = graph.get_all_nodes().into_iter().filter(|n| n.ready).collect();
        let q = query.trim();
        if let Ok(id) = q.parse::<u32>()
            && let Some(n) = nodes.iter().find(|n| n.id == id)
        {
            return Ok(n.clone());
        }
        let want = crate::osc::slug(q);
        let lower = q.to_lowercase();
        let tier = |f: &dyn Fn(&Node) -> bool| -> Vec<Node> { nodes.iter().filter(|n| f(n)).cloned().collect() };
        let tiers = vec![
            tier(&|n| self.node_key(n) == q || n.display_name() == q),
            tier(&|n| {
                self.node_key(n).eq_ignore_ascii_case(q)
                    || n.display_name().eq_ignore_ascii_case(q)
                    || n.name.eq_ignore_ascii_case(q)
            }),
            tier(&|n| !want.is_empty() && crate::osc::slug(n.display_name()) == want),
            tier(&|n| {
                n.display_name().to_lowercase().contains(&lower) || n.name.to_lowercase().contains(&lower)
            }),
        ];
        let plays_role = |n: &Node, d: PortDirection| match n.node_type {
            Some(NodeType::Sink) | Some(NodeType::StreamInput) => d == PortDirection::Input,
            Some(NodeType::Source) | Some(NodeType::StreamOutput) => d == PortDirection::Output,
            _ => true,
        };
        let is_device = |n: &Node| {
            matches!(
                n.node_type,
                Some(NodeType::Sink) | Some(NodeType::Source) | Some(NodeType::Duplex) | Some(NodeType::Plugin)
            )
        };
        for candidates in tiers {
            match candidates.len() {
                0 => continue,
                1 => return Ok(candidates[0].clone()),
                _ => {
                    if let Some(d) = role {
                        let by_role: Vec<&Node> = candidates.iter().filter(|n| plays_role(n, d)).collect();
                        if by_role.len() == 1 {
                            return Ok(by_role[0].clone());
                        }
                    }
                    let devices: Vec<&Node> = candidates.iter().filter(|n| is_device(n)).collect();
                    if role.is_none() && devices.len() == 1 {
                        return Ok(devices[0].clone());
                    }
                    return Err(ambiguous(
                        "node",
                        q,
                        candidates
                            .iter()
                            .map(|n| format!("{} ({}, id {})", n.display_name(), type_label(n.node_type), n.id))
                            .collect(),
                    ));
                }
            }
        }
        Err(format!("no node matches \"{q}\""))
    }

    fn resolve_endpoint(&self, graph: &GraphState, query: &str, dir: Option<PortDirection>) -> Result<Endpoint, String> {
        let q = query.trim();
        if let Ok(id) = q.parse::<u32>() {
            if let Some(p) = graph.get_port(id) {
                return Ok(Endpoint::Port(p));
            }
            if let Some(n) = graph.get_node(id).filter(|n| n.ready) {
                return Ok(Endpoint::Node(n));
            }
        }
        let mut errors = Vec::new();
        for (pos, _) in q.rmatch_indices(':') {
            let (node_part, port_part) = (&q[..pos], &q[pos + 1..]);
            if node_part.is_empty() || port_part.is_empty() {
                continue;
            }
            match self.resolve_node_for(graph, node_part, dir) {
                Ok(node) => {
                    let ports: Vec<Port> = graph
                        .get_ports_for_node(node.id)
                        .into_iter()
                        .filter(|p| dir.is_none_or(|d| p.direction == d))
                        .filter(|p| port_matches(p, port_part))
                        .collect();
                    match ports.len() {
                        1 => return Ok(Endpoint::Port(ports[0].clone())),
                        0 => errors.push(format!("{} has no {}port \"{port_part}\"", node.display_name(), dir.map(|d| format!("{} ", direction_label(d).to_lowercase())).unwrap_or_default())),
                        _ => errors.push(ambiguous("port", port_part, ports.iter().map(|p| format!("{} ({})", port_label(p), p.id)).collect())),
                    }
                }
                Err(e) if e.starts_with('"') => errors.push(e),
                Err(_) => {}
            }
        }
        match self.resolve_node_for(graph, q, dir) {
            Ok(n) => Ok(Endpoint::Node(n)),
            Err(e) => Err(errors.into_iter().next().unwrap_or(e)),
        }
    }

    fn resolve_plugin(&self, query: &str) -> Result<u64, String> {
        let mgr = self
            .rust()
            .plugin_manager
            .as_ref()
            .ok_or_else(|| "ZestBay is still starting up.".to_string())?;
        let q = query.trim();
        let rows: Vec<(u64, &crate::plugin::PluginInstanceInfo)> =
            mgr.active_instances().iter().map(|(id, i)| (*id, i)).collect();
        let want = crate::osc::slug(q);
        let lower = q.to_lowercase();
        let number = q.parse::<u64>().ok();
        let tier = |f: &dyn Fn(u64, &crate::plugin::PluginInstanceInfo) -> bool| -> Vec<u64> {
            let mut ids: Vec<u64> = rows.iter().filter(|(id, i)| f(*id, i)).map(|(id, _)| *id).collect();
            ids.sort();
            ids
        };
        let tiers = vec![
            tier(&|_, i| i.stable_id == q || i.display_name == q),
            tier(&|id, i| number.is_some_and(|n| i.pw_node_id.map(u64::from) == Some(n) || id == n)),
            tier(&|_, i| i.display_name.eq_ignore_ascii_case(q)),
            tier(&|_, i| !want.is_empty() && crate::osc::slug(&i.display_name) == want),
            tier(&|_, i| i.display_name.to_lowercase().contains(&lower)),
        ];
        let label = |id: &u64| {
            mgr.get_instance(*id)
                .map(|i| format!("{} ({})", i.display_name, crate::osc::slug(&i.display_name)))
                .unwrap_or_default()
        };
        pick("plugin", q, tiers, label)
    }

    fn plugin_info(&self, id: u64) -> Result<crate::plugin::PluginInstanceInfo, String> {
        self.rust()
            .plugin_manager
            .as_ref()
            .and_then(|m| m.get_instance(id))
            .cloned()
            .ok_or_else(|| "That plugin is gone.".to_string())
    }

    fn running_node(&self, id: u64) -> Result<u32, String> {
        let info = self.plugin_info(id)?;
        info.pw_node_id
            .ok_or_else(|| format!("{} is not running right now.", info.display_name))
    }

    fn plugin_json(&self, id: u64, info: &crate::plugin::PluginInstanceInfo) -> Value {
        let preset = self
            .rust()
            .presets
            .selected_name(&info.stable_id, &info.plugin_uri)
            .unwrap_or("")
            .to_string();
        json!({
            "id": id,
            "key": crate::osc::slug(&info.display_name),
            "name": info.display_name,
            "stableId": info.stable_id,
            "uri": info.plugin_uri,
            "format": info.format.as_str(),
            "nodeId": info.pw_node_id,
            "enabled": info.enabled,
            "bypassed": info.bypassed,
            "state": info.run_state.as_str(),
            "preset": preset,
        })
    }

    fn node_json(&self, n: &Node, default_key: &str) -> Value {
        let key = self.node_key(n);
        let mut v = json!({
            "id": n.id,
            "name": n.display_name(),
            "pwName": n.name,
            "key": key,
            "type": type_label(n.node_type),
            "media": media_label(n.media_type),
            "virtual": n.is_virtual,
            "default": !default_key.is_empty() && key == default_key,
        });
        if let Some((level, muted)) = self.volume_state(n) {
            v["volume"] = json!(level);
            v["muted"] = json!(muted);
        }
        let vkey = self.volume_key(n);
        if self.rust().volumes.is_master(&vkey) {
            v["master"] = json!(true);
        }
        if self.rust().volumes.in_tray(&vkey) {
            v["tray"] = json!(true);
        }
        if let Some(ref hw) = n.hw_volume {
            v["hwVolume"] = json!(hw.level);
            if let Some(db) = hw.db {
                v["hwDb"] = json!(db);
            }
            if let Some(m) = hw.mute {
                v["hwMuted"] = json!(m);
            }
        }
        if !n.media_name.is_empty() && n.media_name != n.display_name() {
            v["mediaName"] = json!(n.media_name);
        }
        if let Some(ref vdev) = n.vdev_id {
            v["vdevId"] = json!(vdev);
        }
        v
    }

    fn port_ref(&self, graph: &GraphState, port_id: u32) -> Value {
        match graph.get_port(port_id) {
            Some(p) => {
                let node = graph.get_node(p.node_id);
                json!({
                    "portId": p.id,
                    "port": port_label(&p),
                    "nodeId": p.node_id,
                    "node": node.as_ref().map(|n| n.display_name().to_string()).unwrap_or_default(),
                })
            }
            None => json!({ "portId": port_id }),
        }
    }

    fn link_json(&self, graph: &GraphState, l: &crate::pipewire::Link) -> Value {
        json!({
            "id": l.id,
            "active": l.active,
            "output": self.port_ref(graph, l.output_port_id),
            "input": self.port_ref(graph, l.input_port_id),
        })
    }

    fn default_key(self: &mut Pin<&mut Self>) -> String {
        self.as_mut().get_default_node().to_string()
    }

    fn resolve_vdev(&self, query: &str) -> Result<VirtualDevice, String> {
        let q = query.trim();
        let vdevs = self.rust().subgraphs.vdevs.clone();
        let tiers = vec![
            vdevs.iter().filter(|v| v.id == q || v.name == q).cloned().collect(),
            vdevs.iter().filter(|v| v.name.eq_ignore_ascii_case(q)).cloned().collect(),
            vdevs
                .iter()
                .filter(|v| v.name.to_lowercase().contains(&q.to_lowercase()))
                .cloned()
                .collect(),
        ];
        pick("virtual device", q, tiers, |v: &VirtualDevice| format!("{} ({})", v.name, v.id))
    }

    fn resolve_rule(&self, query: &str) -> Result<String, String> {
        let q = query.trim();
        let ids: Vec<String> = self
            .rust()
            .patchbay
            .as_ref()
            .map(|p| p.rules().iter().map(|r| r.id.clone()).collect())
            .unwrap_or_default();
        let tiers = vec![
            ids.iter().filter(|id| *id == q).cloned().collect(),
            ids.iter().filter(|id| id.starts_with(q)).cloned().collect(),
        ];
        pick("rule", q, tiers, |id: &String| id.clone())
    }

    fn json_call(text: QString) -> Value {
        serde_json::from_str(&text.to_string()).unwrap_or(Value::Null)
    }

    pub(super) fn handle_control(mut self: Pin<&mut Self>, request: Request) -> Reply {
        match request {
            Request::Ping => Ok((json!({ "version": env!("CARGO_PKG_VERSION") }), false)),
            Request::Status => self.as_mut().control_status(),
            Request::Nodes => {
                let graph = self.graph_state()?;
                let default_key = self.default_key();
                let mut nodes: Vec<Node> = graph.get_all_nodes().into_iter().filter(|n| n.ready).collect();
                nodes.sort_by_key(|n| n.id);
                let rows: Vec<Value> = nodes
                    .iter()
                    .map(|n| {
                        let mut v = self.node_json(n, &default_key);
                        let ports = graph.get_ports_for_node(n.id);
                        v["inputs"] = json!(ports.iter().filter(|p| p.direction == PortDirection::Input).count());
                        v["outputs"] = json!(ports.iter().filter(|p| p.direction == PortDirection::Output).count());
                        v
                    })
                    .collect();
                Ok((json!(rows), false))
            }
            Request::Node { node } => {
                let graph = self.graph_state()?;
                let n = self.resolve_node(&graph, &node)?;
                let default_key = self.default_key();
                let links = graph.get_all_links();
                let mut v = self.node_json(&n, &default_key);
                let ports: Vec<Value> = sorted_ports(graph.get_ports_for_node(n.id))
                    .iter()
                    .map(|p| {
                        let peers: Vec<Value> = links
                            .iter()
                            .filter_map(|l| {
                                if l.output_port_id == p.id {
                                    Some(self.port_ref(&graph, l.input_port_id))
                                } else if l.input_port_id == p.id {
                                    Some(self.port_ref(&graph, l.output_port_id))
                                } else {
                                    None
                                }
                            })
                            .collect();
                        json!({
                            "id": p.id,
                            "name": port_label(p),
                            "pwName": p.name,
                            "direction": direction_label(p.direction),
                            "media": media_label(p.media_type),
                            "links": peers,
                        })
                    })
                    .collect();
                v["ports"] = json!(ports);
                if let Some(mgr) = self.rust().plugin_manager.as_ref()
                    && let Some((id, info)) = mgr.active_instances().iter().find(|(_, i)| i.pw_node_id == Some(n.id))
                {
                    v["plugin"] = self.plugin_json(*id, info);
                }
                Ok((v, false))
            }
            Request::Links => {
                let graph = self.graph_state()?;
                let mut links = graph.get_all_links();
                links.sort_by_key(|l| l.id);
                let rows: Vec<Value> = links.iter().map(|l| self.link_json(&graph, l)).collect();
                Ok((json!(rows), false))
            }
            Request::Connect { output, input } => self.as_mut().control_connect(&output, &input),
            Request::Disconnect { from, to } => self.as_mut().control_disconnect(&from, to.as_deref()),
            Request::Volume { node, value, hw } => {
                let graph = self.graph_state()?;
                let n = self.resolve_node(&graph, &node)?;
                if !hw {
                    let (current, muted) = self.volume_state(&n).ok_or_else(|| self.no_volume_reason(&n))?;
                    let level = match value {
                        None => return Ok((self.level_json(&n, current, muted), false)),
                        Some(text) => parse_level(&text, current, self.volume_db_offset(&n))?,
                    };
                    self.as_mut().set_target_level(n.id, level);
                    return Ok((self.level_json(&n, level, muted), true));
                }
                let current = n
                    .hw_volume
                    .as_ref()
                    .map(|h| h.level as f64)
                    .ok_or_else(|| format!("{} has no hardware volume", n.display_name()))?;
                match value {
                    None => Ok((json!({ "node": n.display_name(), "id": n.id, "volume": current, "hw": true }), false)),
                    Some(text) => {
                        let level = parse_level(&text, current, self.volume_db_offset(&n))?;
                        self.as_mut().set_node_hw_volume(n.id, level);
                        Ok((json!({ "node": n.display_name(), "id": n.id, "volume": level, "hw": true }), true))
                    }
                }
            }
            Request::Mute { node, state, hw } => {
                let graph = self.graph_state()?;
                let n = self.resolve_node(&graph, &node)?;
                if !hw {
                    let (_, current) = self.volume_state(&n).ok_or_else(|| format!("{} can't be muted", n.display_name()))?;
                    let muted = state.apply(current);
                    self.as_mut().set_target_muted(n.id, muted);
                    return Ok((json!({ "node": n.display_name(), "id": n.id, "muted": muted, "hw": false }), true));
                }
                let current = n
                    .hw_volume
                    .as_ref()
                    .and_then(|h| h.mute)
                    .ok_or_else(|| format!("{} can't be hardware-muted", n.display_name()))?;
                let muted = state.apply(current);
                self.as_mut().set_node_hw_mute(n.id, muted);
                Ok((json!({ "node": n.display_name(), "id": n.id, "muted": muted, "hw": true }), true))
            }
            Request::Master { value } => {
                let n = self.master_node().ok_or_else(|| self.no_master_reason())?;
                let (current, muted) = self.volume_state(&n).ok_or_else(|| self.no_master_reason())?;
                match value {
                    None => Ok((self.level_json(&n, current, muted), false)),
                    Some(text) => {
                        let level = parse_level(&text, current, self.volume_db_offset(&n))?;
                        self.as_mut().set_target_level(n.id, level);
                        self.show_volume_osd(&n);
                        Ok((self.level_json(&n, level, muted), true))
                    }
                }
            }
            Request::MasterMute { state } => {
                let n = self.master_node().ok_or_else(|| self.no_master_reason())?;
                let (level, current) = self.volume_state(&n).ok_or_else(|| self.no_master_reason())?;
                let muted = state.apply(current);
                self.as_mut().set_target_muted(n.id, muted);
                self.show_volume_osd(&n);
                Ok((self.level_json(&n, level, muted), true))
            }
            Request::MasterTarget { node, clear } => {
                if clear {
                    self.as_mut().set_master_key(None);
                } else if let Some(q) = node {
                    let graph = self.graph_state()?;
                    let n = self.resolve_node(&graph, &q)?;
                    if self.volume_state(&n).is_none() {
                        return Err(self.no_volume_reason(&n));
                    }
                    let key = self.volume_key(&n);
                    self.as_mut().set_master_key(Some(key));
                }
                Ok((self.master_target_json(), clear))
            }
            Request::PluginVolume { plugin, param, scale, clear, options } => {
                self.as_mut().control_plugin_volume(&plugin, param.as_deref(), scale.as_deref(), clear, &options)
            }
            Request::Tray { node, state } => self.as_mut().control_tray(node.as_deref(), state),
            Request::Default { node, clear } => {
                if clear {
                    self.as_mut().set_default_node(QString::from(""));
                    return Ok((json!({ "default": Value::Null }), true));
                }
                match node {
                    None => {
                        let key = self.default_key();
                        let graph = self.graph_state()?;
                        let current = graph
                            .get_all_nodes()
                            .into_iter()
                            .find(|n| n.ready && !key.is_empty() && self.node_key(n) == key);
                        Ok((
                            json!({
                                "key": if key.is_empty() { Value::Null } else { json!(key) },
                                "name": current.as_ref().map(|n| n.display_name().to_string()),
                                "id": current.as_ref().map(|n| n.id),
                            }),
                            false,
                        ))
                    }
                    Some(q) => {
                        let graph = self.graph_state()?;
                        let n = self.resolve_node(&graph, &q)?;
                        let key = self.node_key(&n);
                        self.as_mut().set_default_node(QString::from(&key));
                        Ok((json!({ "key": key, "name": n.display_name(), "id": n.id }), true))
                    }
                }
            }
            Request::Plugins => {
                let mgr = self.rust().plugin_manager.as_ref().ok_or("ZestBay is still starting up.")?;
                let mut rows: Vec<(u64, crate::plugin::PluginInstanceInfo)> =
                    mgr.active_instances().iter().map(|(id, i)| (*id, i.clone())).collect();
                rows.sort_by_key(|(id, _)| *id);
                let out: Vec<Value> = rows.iter().map(|(id, i)| self.plugin_json(*id, i)).collect();
                Ok((json!(out), false))
            }
            Request::Catalog { query, format } => {
                let mgr = self.rust().plugin_manager.as_ref().ok_or("ZestBay is still starting up.")?;
                let lower = query.as_deref().map(str::to_lowercase).unwrap_or_default();
                let rows: Vec<Value> = mgr
                    .available_plugins()
                    .iter()
                    .filter(|p| format.as_deref().is_none_or(|f| p.format.as_str().eq_ignore_ascii_case(f)))
                    .filter(|p| lower.is_empty() || p.name.to_lowercase().contains(&lower) || p.uri.to_lowercase().contains(&lower))
                    .map(|p| {
                        json!({
                            "uri": p.uri,
                            "name": p.name,
                            "format": p.format.as_str(),
                            "category": p.category.display_name(),
                            "compatible": p.compatible,
                        })
                    })
                    .collect();
                Ok((json!({ "scanning": self.rust().plugins_scanning || self.rust().plugins_rescanning, "plugins": rows }), false))
            }
            Request::Rescan => {
                self.as_mut().rescan_plugins();
                Ok((json!({ "started": true }), false))
            }
            Request::PluginShow { plugin } => {
                let id = self.resolve_plugin(&plugin)?;
                let info = self.plugin_info(id)?;
                let mut v = self.plugin_json(id, &info);
                v["params"] = json!(info.parameters.iter().map(param_json).collect::<Vec<_>>());
                if let Some(node_id) = info.pw_node_id {
                    v["presets"] = Self::json_call(self.as_mut().get_plugin_presets_json(node_id));
                }
                Ok((v, false))
            }
            Request::PluginAdd { query, format } => self.as_mut().control_add_plugin(&query, format.as_deref()),
            Request::PluginRemove { plugin } => {
                let id = self.resolve_plugin(&plugin)?;
                let info = self.plugin_info(id)?;
                match info.pw_node_id {
                    Some(node_id) => self.as_mut().remove_plugin(node_id),
                    None => self.as_mut().remove_plugin_by_stable_id(QString::from(&info.stable_id)),
                }
                Ok((json!({ "removed": info.display_name }), true))
            }
            Request::PluginState { plugin, action } => {
                let id = self.resolve_plugin(&plugin)?;
                let info = self.plugin_info(id)?;
                match action {
                    PluginAction::Enable => self.as_mut().set_instance_enabled(id, true),
                    PluginAction::Disable => self.as_mut().set_instance_enabled(id, false),
                    PluginAction::Toggle => self.as_mut().set_instance_enabled(id, !info.enabled),
                    PluginAction::Bypass => self.as_mut().set_instance_bypass(id, true),
                    PluginAction::Unbypass => self.as_mut().set_instance_bypass(id, false),
                }
                let after = self.plugin_info(id)?;
                Ok((self.plugin_json(id, &after), true))
            }
            Request::PluginUi { plugin } => {
                let id = self.resolve_plugin(&plugin)?;
                let node_id = self.running_node(id)?;
                self.as_mut().open_plugin_ui(node_id);
                Ok((json!({ "opened": self.plugin_info(id)?.display_name }), false))
            }
            Request::Params { plugin } => {
                let id = self.resolve_plugin(&plugin)?;
                let info = self.plugin_info(id)?;
                Ok((json!({ "plugin": info.display_name, "params": info.parameters.iter().map(param_json).collect::<Vec<_>>() }), false))
            }
            Request::Param { plugin, param, value } => {
                let id = self.resolve_plugin(&plugin)?;
                let info = self.plugin_info(id)?;
                let p = find_param(&info, &param)?;
                match value {
                    None => Ok((json!({ "plugin": info.display_name, "param": param_json(&p) }), false)),
                    Some(text) => {
                        let v = parse_param(&text, &p)?;
                        self.as_mut().set_instance_parameter(id, p.port_index, v);
                        let mut updated = p.clone();
                        updated.value = v;
                        Ok((json!({ "plugin": info.display_name, "param": param_json(&updated) }), true))
                    }
                }
            }
            Request::Presets { plugin } => {
                let id = self.resolve_plugin(&plugin)?;
                let node_id = self.running_node(id)?;
                let mut v = Self::json_call(self.as_mut().get_plugin_presets_json(node_id));
                v["plugin"] = json!(self.plugin_info(id)?.display_name);
                Ok((v, false))
            }
            Request::PresetLoad { plugin, name } => {
                let id = self.resolve_plugin(&plugin)?;
                let node_id = self.running_node(id)?;
                if !self.as_mut().apply_plugin_preset(node_id, QString::from(&name)) {
                    return Err(format!("{} has no preset \"{name}\"", self.plugin_info(id)?.display_name));
                }
                Ok((json!({ "plugin": self.plugin_info(id)?.display_name, "preset": name }), true))
            }
            Request::PresetSave { plugin, name } => {
                let name = name.trim().to_string();
                if name.is_empty() {
                    return Err("Give the preset a name.".into());
                }
                let id = self.resolve_plugin(&plugin)?;
                let node_id = self.running_node(id)?;
                if !self.as_mut().save_plugin_preset(node_id, QString::from(&name)) {
                    return Err(format!("Could not save the preset \"{name}\"."));
                }
                Ok((json!({ "plugin": self.plugin_info(id)?.display_name, "preset": name }), true))
            }
            Request::Rules => {
                let rules = Self::json_call(self.as_mut().get_rules_json());
                Ok((
                    json!({
                        "enabled": self.rust().patchbay_enabled,
                        "exclusive": self.rust().patchbay_exclusive,
                        "rules": rules,
                    }),
                    false,
                ))
            }
            Request::RulesSet { state } => {
                let on = state.apply(self.rust().patchbay_enabled);
                self.as_mut().toggle_patchbay(on);
                if on {
                    self.as_mut().apply_rules();
                }
                Ok((json!({ "enabled": on }), false))
            }
            Request::Exclusive { state } => match state {
                None => Ok((json!({ "exclusive": self.rust().patchbay_exclusive }), false)),
                Some(state) => {
                    let on = state.apply(self.rust().patchbay_exclusive);
                    self.as_mut().toggle_patchbay_exclusive(on);
                    Ok((json!({ "exclusive": on }), false))
                }
            },
            Request::RulesApply => {
                if !self.rust().patchbay_enabled {
                    return Err("Patchbay rules are off; turn them on with: zbctl rules on".into());
                }
                self.as_mut().apply_rules();
                Ok((json!({ "applied": true }), false))
            }
            Request::RulesSnapshot => {
                self.as_mut().snapshot_rules();
                let count = self.rust().patchbay.as_ref().map(|p| p.rules().len()).unwrap_or(0);
                Ok((json!({ "rules": count }), false))
            }
            Request::RuleSet { id, state } => {
                let id = self.resolve_rule(&id)?;
                let current = self
                    .rust()
                    .patchbay
                    .as_ref()
                    .and_then(|p| p.rules().iter().find(|r| r.id == id).map(|r| r.enabled))
                    .unwrap_or(false);
                let want = state.apply(current);
                if want != current {
                    self.as_mut().toggle_rule(QString::from(&id));
                }
                Ok((json!({ "id": id, "enabled": want }), false))
            }
            Request::RuleRemove { id } => {
                let id = self.resolve_rule(&id)?;
                self.as_mut().remove_rule(QString::from(&id));
                Ok((json!({ "removed": id }), false))
            }
            Request::Sessions => Ok((
                json!({
                    "current": crate::session::current_name(),
                    "path": crate::session::dir().to_string_lossy(),
                    "sessions": crate::session::list(),
                }),
                false,
            )),
            Request::SessionSwitch { name } => {
                self.as_mut().begin_session_swap(&name)?;
                Ok((json!({ "switching": name }), false))
            }
            Request::SessionCreate { name } => {
                crate::session::create(name.trim())?;
                self.as_mut().session_changed();
                Ok((json!({ "created": name.trim() }), false))
            }
            Request::SessionDelete { name } => {
                crate::session::delete(&name)?;
                self.as_mut().session_changed();
                Ok((json!({ "deleted": name }), false))
            }
            Request::Vdevs => Ok((json!(self.rust().subgraphs.vdevs), false)),
            Request::VdevAdd { name, kind, channels } => {
                let kind = match kind {
                    VdevKind::Sink => "sink",
                    VdevKind::Source => "source",
                };
                let id = self
                    .as_mut()
                    .add_virtual_device(QString::from(&name), QString::from(kind), channels)
                    .to_string();
                if id.is_empty() {
                    return Err("Give the virtual device a name.".into());
                }
                let vd = self.resolve_vdev(&id)?;
                Ok((json!(vd), true))
            }
            Request::VdevSet { vdev, name, channels } => {
                let vd = self.resolve_vdev(&vdev)?;
                let new_name = name.unwrap_or_else(|| vd.name.clone());
                let new_channels = channels.unwrap_or(vd.channels);
                self.as_mut()
                    .update_virtual_device(QString::from(&vd.id), QString::from(&new_name), new_channels);
                let after = self.resolve_vdev(&vd.id)?;
                Ok((json!(after), true))
            }
            Request::VdevRemove { vdev } => {
                let vd = self.resolve_vdev(&vdev)?;
                self.as_mut().remove_virtual_device(QString::from(&vd.id));
                Ok((json!({ "removed": vd.name }), true))
            }
            Request::Window { action } => {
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
            Request::Quit => Ok((json!({ "quitting": true }), false)),
            Request::Restart => {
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
    }

    fn control_status(mut self: Pin<&mut Self>) -> Reply {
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
        Ok((
            json!({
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

    fn control_connect(mut self: Pin<&mut Self>, output: &str, input: &str) -> Reply {
        let graph = self.graph_state()?;
        let from = self.resolve_endpoint(&graph, output, Some(PortDirection::Output))?;
        let to = self.resolve_endpoint(&graph, input, Some(PortDirection::Input))?;
        let pairs: Vec<(Port, Port)> = match (from, to) {
            (Endpoint::Port(a), Endpoint::Port(b)) => {
                let (out, inp) = match (a.direction, b.direction) {
                    (PortDirection::Output, PortDirection::Input) => (a, b),
                    (PortDirection::Input, PortDirection::Output) => (b, a),
                    _ => return Err("Connect an output port to an input port.".into()),
                };
                vec![(out, inp)]
            }
            (Endpoint::Node(a), Endpoint::Node(b)) => {
                let outs = sorted_ports(graph.get_output_ports(a.id));
                let ins = sorted_ports(graph.get_input_ports(b.id));
                let mut pairs = Vec::new();
                for media in [
                    Some(crate::pipewire::MediaType::Audio),
                    Some(crate::pipewire::MediaType::Midi),
                    Some(crate::pipewire::MediaType::Video),
                    None,
                ] {
                    let o: Vec<&Port> = outs.iter().filter(|p| p.media_type == media).collect();
                    let i: Vec<&Port> = ins.iter().filter(|p| p.media_type == media).collect();
                    if o.is_empty() || i.is_empty() {
                        continue;
                    }
                    if o.len() == 1 {
                        pairs.extend(i.iter().map(|ip| (o[0].clone(), (*ip).clone())));
                    } else if i.len() == 1 {
                        pairs.extend(o.iter().map(|op| ((*op).clone(), i[0].clone())));
                    } else {
                        pairs.extend(o.iter().zip(i.iter()).map(|(op, ip)| ((*op).clone(), (*ip).clone())));
                    }
                }
                if pairs.is_empty() {
                    return Err(format!(
                        "{} has no outputs that match the inputs of {}",
                        a.display_name(),
                        b.display_name()
                    ));
                }
                pairs
            }
            _ => return Err("Give two ports (Node:port) or two nodes, not one of each.".into()),
        };
        let mut made = Vec::new();
        let mut skipped = Vec::new();
        for (out, inp) in pairs {
            let row = json!({ "output": self.port_ref(&graph, out.id), "input": self.port_ref(&graph, inp.id) });
            if graph.find_link(out.id, inp.id).is_some() {
                skipped.push(row);
                continue;
            }
            let blocked = self
                .as_mut()
                .blocked_reason(out.id, inp.id)
                .to_string();
            if !blocked.is_empty() {
                return Err(format!("Blocked by rule {blocked}. Remove the block to connect."));
            }
            self.as_mut().connect_ports(out.id, inp.id);
            made.push(row);
        }
        Ok((json!({ "connected": made, "alreadyConnected": skipped }), !made.is_empty()))
    }

    fn control_disconnect(mut self: Pin<&mut Self>, from: &str, to: Option<&str>) -> Reply {
        let graph = self.graph_state()?;
        let links = graph.get_all_links();
        let selected: Vec<crate::pipewire::Link> = match to {
            None => {
                if let Ok(id) = from.trim().parse::<u32>()
                    && let Some(l) = graph.get_link(id)
                {
                    vec![l]
                } else {
                    match self.resolve_endpoint(&graph, from, None)? {
                        Endpoint::Port(p) => links
                            .into_iter()
                            .filter(|l| l.output_port_id == p.id || l.input_port_id == p.id)
                            .collect(),
                        Endpoint::Node(n) => links
                            .into_iter()
                            .filter(|l| l.output_node_id == n.id || l.input_node_id == n.id)
                            .collect(),
                    }
                }
            }
            Some(to) => {
                let a = self.resolve_endpoint(&graph, from, Some(PortDirection::Output))?;
                let b = self.resolve_endpoint(&graph, to, Some(PortDirection::Input))?;
                let touches = |l: &crate::pipewire::Link, e: &Endpoint, out_side: bool| match e {
                    Endpoint::Port(p) => if out_side { l.output_port_id == p.id } else { l.input_port_id == p.id },
                    Endpoint::Node(n) => if out_side { l.output_node_id == n.id } else { l.input_node_id == n.id },
                };
                links
                    .into_iter()
                    .filter(|l| (touches(l, &a, true) && touches(l, &b, false)) || (touches(l, &b, true) && touches(l, &a, false)))
                    .collect()
            }
        };
        if selected.is_empty() {
            return Err("Nothing is connected there.".into());
        }
        let rows: Vec<Value> = selected.iter().map(|l| self.link_json(&graph, l)).collect();
        for l in &selected {
            self.as_mut().disconnect_link(l.id);
        }
        Ok((json!({ "disconnected": rows }), true))
    }

    fn level_json(&self, n: &Node, level: f64, muted: bool) -> Value {
        let key = self.volume_key(n);
        let mut v = json!({
            "node": self.volume_name(n),
            "id": n.id,
            "key": key,
            "volume": level,
            "db": db_json(level, self.volume_db_offset(n)),
            "muted": muted,
            "hw": false,
        });
        if let Some(s) = self.plugin_volume(n.id) {
            v["param"] = json!(if s.param.name.is_empty() { s.param.symbol.clone() } else { s.param.name.clone() });
        }
        v
    }

    fn no_volume_reason(&self, n: &Node) -> String {
        if n.node_type == Some(NodeType::Plugin) {
            format!(
                "{} has no volume yet; pick one of its parameters with: zbctl plugin volume \"{}\" PARAM",
                self.volume_name(n),
                self.volume_name(n)
            )
        } else {
            format!("{} has no volume", n.display_name())
        }
    }

    fn no_master_reason(&self) -> String {
        match self.rust().volumes.master.as_deref() {
            Some(key) => format!("The master volume node ({key}) isn't here right now, or has no volume."),
            None => "No master volume: mark a node with zbctl master --set NODE, or set a default node.".into(),
        }
    }

    fn master_target_json(&self) -> Value {
        let explicit = self.rust().volumes.master.clone();
        let node = self.master_node();
        let state = node.as_ref().and_then(|n| self.volume_state(n));
        json!({
            "key": explicit,
            "fallback": explicit.is_none(),
            "node": node.as_ref().map(|n| self.volume_name(n)),
            "id": node.as_ref().map(|n| n.id),
            "volume": state.map(|s| s.0),
            "muted": state.map(|s| s.1),
        })
    }

    fn plugin_volume_json(&self, id: u64) -> Result<Value, String> {
        let info = self.plugin_info(id)?;
        let mut v = json!({ "plugin": info.display_name, "param": Value::Null });
        if let Some(node_id) = info.pw_node_id
            && let Some(s) = self.plugin_volume(node_id)
        {
            v["param"] = json!({
                "index": s.param.port_index,
                "symbol": s.param.symbol,
                "name": s.param.name,
                "scale": s.mapping.scale.as_str(),
                "value": s.param.value,
                "min": s.param.min,
                "max": s.param.max,
                "ceiling": s.mapping.ceiling,
                "top": vol::top_value(&s.param, s.mapping.scale, s.mapping.ceiling),
            });
            v["mute"] = json!(s.mapping.mute.as_str());
            v["muteSwitch"] = json!(s.mapping.mute_switch);
            if let Some(n) = self.rust().graph.as_ref().and_then(|g| g.get_node(node_id))
                && let Some((level, muted)) = self.volume_state(&n)
            {
                v["volume"] = json!(level);
                v["db"] = db_json(level, s.mapping.db_offset(&s.param).unwrap_or(0.0));
                v["muted"] = json!(muted);
            }
        } else if let Some(m) = self.rust().volumes.plugin(&info.stable_id) {
            v["param"] = json!({ "index": m.port_index, "symbol": m.symbol, "scale": m.scale.as_str() });
        }
        Ok(v)
    }

    fn control_plugin_volume(
        mut self: Pin<&mut Self>,
        plugin: &str,
        param: Option<&str>,
        scale: Option<&str>,
        clear: bool,
        options: &zestbay_ctl::VolumeOptions,
    ) -> Reply {
        let id = self.resolve_plugin(plugin)?;
        let info = self.plugin_info(id)?;
        let mute = match options.mute.as_deref() {
            Some(text) => Some(vol::MuteMode::parse(text).ok_or_else(|| format!("\"{text}\" is not a mute mode: use lower, off or both"))?),
            None => None,
        };
        let switch = match options.mute_switch.as_deref() {
            Some("none") | Some("") => Some(None),
            Some(text) => Some(Some(find_param(&info, text)?.symbol.clone())),
            None => None,
        };
        let max = match options.max.as_deref() {
            Some("default") | Some("") => Some(None),
            Some(text) => {
                let t = text.trim().trim_end_matches(|c: char| c.is_ascii_alphabetic() || c.is_whitespace());
                Some(Some(t.parse::<f32>().map_err(|_| format!("\"{text}\" is not a number; use a value or default"))?))
            }
            None => None,
        };
        let scale = match scale {
            Some(text) => Some(
                vol::Scale::parse(text).ok_or_else(|| format!("\"{text}\" is not a scale: use db, gain or range"))?,
            ),
            None => None,
        };
        if clear {
            self.as_mut().map_plugin_volume(id, None, None)?;
            return Ok((self.plugin_volume_json(id)?, true));
        }
        let port = match param {
            Some(text) => Some(find_param(&info, text)?.port_index),
            None if scale.is_some() => Some(
                self.rust()
                    .volumes
                    .plugin(&info.stable_id)
                    .map(|m| m.find_param(&info.parameters).map(|p| p.port_index).unwrap_or(m.port_index))
                    .ok_or_else(|| format!("{} has no volume parameter yet; name one first", info.display_name))?,
            ),
            None => None,
        };
        let mut changed = false;
        if port.is_some() {
            self.as_mut().map_plugin_volume(id, port, scale)?;
            changed = true;
        }
        if let Some(max) = max {
            self.as_mut().set_plugin_volume_ceiling(id, max)?;
            changed = true;
        }
        if mute.is_some() || switch.is_some() {
            self.as_mut().set_plugin_volume_mute(id, mute, switch)?;
            changed = true;
        }
        Ok((self.plugin_volume_json(id)?, changed))
    }

    fn control_tray(mut self: Pin<&mut Self>, node: Option<&str>, state: Option<zestbay_ctl::Switch>) -> Reply {
        let available = self.rust().tray_state.is_some();
        let Some(q) = node else {
            let keys = self.rust().volumes.tray.clone();
            let rows: Vec<Value> = keys
                .iter()
                .map(|key| {
                    let n = self.node_by_volume_key(key);
                    let state = n.as_ref().and_then(|n| self.volume_state(n));
                    json!({
                        "key": key,
                        "node": n.as_ref().map(|n| self.volume_name(n)),
                        "id": n.as_ref().map(|n| n.id),
                        "volume": state.map(|s| s.0),
                        "muted": state.map(|s| s.1),
                    })
                })
                .collect();
            return Ok((json!({ "trayAvailable": available, "nodes": rows }), false));
        };
        let graph = self.graph_state()?;
        let n = self.resolve_node(&graph, q)?;
        let key = self.volume_key(&n);
        let current = self.rust().volumes.in_tray(&key);
        let on = match state {
            None => current,
            Some(s) => s.apply(current),
        };
        if on && !current && self.volume_state(&n).is_none() {
            return Err(self.no_volume_reason(&n));
        }
        if on != current {
            self.as_mut().set_tray_key(&key, on);
        }
        Ok((
            json!({ "node": self.volume_name(&n), "id": n.id, "key": key, "tray": on, "trayAvailable": available }),
            false,
        ))
    }

    fn control_add_plugin(mut self: Pin<&mut Self>, query: &str, format: Option<&str>) -> Reply {
        let (uri, name, fmt) = {
            let mgr = self.rust().plugin_manager.as_ref().ok_or("ZestBay is still starting up.")?;
            let q = query.trim();
            let lower = q.to_lowercase();
            let catalog: Vec<&crate::plugin::PluginInfo> = mgr
                .available_plugins()
                .iter()
                .filter(|p| format.is_none_or(|f| p.format.as_str().eq_ignore_ascii_case(f)))
                .collect();
            let tier = |f: &dyn Fn(&crate::plugin::PluginInfo) -> bool| -> Vec<(String, String, String)> {
                catalog
                    .iter()
                    .filter(|p| f(p))
                    .map(|p| (p.uri.clone(), p.name.clone(), p.format.as_str().to_string()))
                    .collect()
            };
            let tiers = vec![
                tier(&|p| p.uri == q),
                tier(&|p| p.name == q),
                tier(&|p| p.name.eq_ignore_ascii_case(q)),
                tier(&|p| p.name.to_lowercase().contains(&lower) || p.uri.to_lowercase().contains(&lower)),
            ];
            let scanning = self.rust().plugins_scanning || self.rust().plugins_rescanning;
            pick("plugin", q, tiers, |(uri, name, fmt): &(String, String, String)| format!("{name} [{fmt}] {uri}"))
                .map_err(|e| if scanning { format!("{e} (the plugin scan is still running)") } else { e })?
        };
        let added = self.as_mut().add_plugin(QString::from(&uri)).to_string();
        if added.is_empty() {
            return Err(format!("Could not add {name}."));
        }
        Ok((json!({ "name": added, "plugin": name, "uri": uri, "format": fmt }), true))
    }
}

fn find_param(info: &crate::plugin::PluginInstanceInfo, param: &str) -> Result<crate::plugin::ParameterValue, String> {
    let want = crate::osc::slug(param);
    info.parameters
        .iter()
        .find(|p| p.symbol == param)
        .or_else(|| info.parameters.iter().find(|p| p.symbol.eq_ignore_ascii_case(param)))
        .or_else(|| info.parameters.iter().find(|p| !p.name.is_empty() && p.name.eq_ignore_ascii_case(param)))
        .or_else(|| info.parameters.iter().find(|p| !p.name.is_empty() && crate::osc::slug(&p.name) == want))
        .or_else(|| param.parse::<usize>().ok().and_then(|i| info.parameters.iter().find(|p| p.port_index == i)))
        .cloned()
        .ok_or_else(|| format!("{} has no parameter \"{param}\"", info.display_name))
}

fn db_json(level: f64, offset: f64) -> Value {
    let db = vol::level_to_db(level) + offset;
    if db.is_finite() { json!((db * 10.0).round() / 10.0) } else { Value::Null }
}

fn param_json(p: &crate::plugin::ParameterValue) -> Value {
    json!({
        "index": p.port_index,
        "symbol": p.symbol,
        "name": p.name,
        "value": p.value,
        "min": p.min,
        "max": p.max,
        "default": p.default,
        "toggle": p.is_toggle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(value: f32, min: f32, max: f32) -> crate::plugin::ParameterValue {
        crate::plugin::ParameterValue {
            port_index: 0,
            symbol: "gain".into(),
            name: "Gain".into(),
            value,
            min,
            max,
            default: 0.0,
            is_toggle: false,
        }
    }

    #[test]
    fn parameter_values() {
        let p = param(0.0, -24.0, 24.0);
        assert_eq!(parse_param("6", &p).unwrap(), 6.0);
        assert_eq!(parse_param("-6", &p).unwrap(), -6.0);
        assert_eq!(parse_param("+3", &param(2.0, -24.0, 24.0)).unwrap(), 5.0);
        assert_eq!(parse_param("50%", &p).unwrap(), 0.0);
        assert_eq!(parse_param("100", &p).unwrap(), 24.0);
        assert_eq!(parse_param("max", &p).unwrap(), 24.0);
        assert_eq!(parse_param("default", &param(5.0, -24.0, 24.0)).unwrap(), 0.0);
        let t = param(0.0, 0.0, 1.0);
        assert_eq!(parse_param("on", &t).unwrap(), 1.0);
        assert_eq!(parse_param("toggle", &t).unwrap(), 1.0);
        assert_eq!(parse_param("-0.25", &param(0.5, 0.0, 1.0)).unwrap(), 0.25);
        assert_eq!(parse_param("+10%", &param(0.5, 0.0, 1.0)).unwrap(), 0.6);
        assert_eq!(parse_param("=-3", &param(0.5, -24.0, 24.0)).unwrap(), -3.0);
        assert!(parse_param("loud", &p).is_err());
    }
}
