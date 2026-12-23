use super::*;

fn connect_pairs(graph: &GraphState, from: Endpoint, to: Endpoint) -> Result<Vec<(Port, Port)>, String> {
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
    Ok(pairs)
}

impl AppController {
    pub(super) fn control_nodes(mut self: Pin<&mut Self>) -> Reply {
        let graph = self.graph_state()?;
        let default_key = self.default_key();
        let mut nodes: Vec<Node> = graph
            .get_all_nodes()
            .into_iter()
            .filter(|n| n.ready && !self.is_nested_edge(n))
            .collect();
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

    pub(super) fn control_node(mut self: Pin<&mut Self>, node: String) -> Reply {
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

    pub(super) fn control_links(&self) -> Reply {
        let graph = self.graph_state()?;
        let mut links = graph.get_all_links();
        links.sort_by_key(|l| l.id);
        let rows: Vec<Value> = links.iter().map(|l| self.link_json(&graph, l)).collect();
        Ok((json!(rows), false))
    }

    pub(super) fn control_connect(mut self: Pin<&mut Self>, output: &str, input: &str) -> Reply {
        let graph = self.graph_state()?;
        let from = self.resolve_endpoint(&graph, output, Some(PortDirection::Output))?;
        let to = self.resolve_endpoint(&graph, input, Some(PortDirection::Input))?;
        let pairs = connect_pairs(&graph, from, to)?;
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

    pub(super) fn control_disconnect(mut self: Pin<&mut Self>, from: &str, to: Option<&str>) -> Reply {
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

    pub(super) fn control_default(mut self: Pin<&mut Self>, node: Option<String>, clear: bool) -> Reply {
        if clear {
            self.as_mut().set_default_node(String::from(""));
            self.as_mut().set_default_midi(String::new());
            return Ok((json!({ "default": Value::Null }), true));
        }
        match node {
            None => {
                let key = self.default_key();
                let midi = self.as_mut().get_default_midi();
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
                        "midi": if midi.is_empty() { Value::Null } else { json!(midi) },
                    }),
                    false,
                ))
            }
            Some(q) => {
                if let Some((key, name)) = self.find_midi_device(&q) {
                    self.as_mut().set_default_midi(key.clone());
                    return Ok((json!({ "midi": key, "midiName": name }), true));
                }
                let graph = self.graph_state()?;
                let n = self.resolve_node(&graph, &q)?;
                if n.media_type == Some(crate::pipewire::MediaType::Midi) {
                    return Err(match self.midi_device_names() {
                        names if names.is_empty() => format!("{} has no MIDI outputs.", n.display_name()),
                        names => format!("Give the name of a MIDI device: {}", names.join(", ")),
                    });
                }
                let key = self.node_key(&n);
                self.as_mut().set_default_node(String::from(&key));
                Ok((json!({ "key": key, "name": n.display_name(), "id": n.id }), true))
            }
        }
    }
}
