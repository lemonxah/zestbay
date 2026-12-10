use super::*;

impl Host {
    pub(super) fn plugin_links(
        &self,
        instance_id: u64,
        keep_node_ids: bool,
        deadline: Instant,
    ) -> Vec<(ObjectId, PendingRelink)> {
        let Some(node_id) = self.plugin_node_id(instance_id) else {
            return Vec::new();
        };
        let end = |node_id: ObjectId, port_id: ObjectId| -> Option<RelinkEnd> {
            let node = self.graph.get_node(node_id)?;
            let port = self.graph.get_port(port_id)?;
            Some(RelinkEnd {
                instance_id: self.instance_for_node(node_id),
                node_id: if keep_node_ids { node_id } else { u32::MAX },
                node_name: node.name,
                port_name: port.name,
            })
        };
        self.graph
            .get_all_links()
            .into_iter()
            .filter(|l| l.output_node_id == node_id || l.input_node_id == node_id)
            .filter_map(|l| {
                Some((
                    l.id,
                    PendingRelink {
                        output: end(l.output_node_id, l.output_port_id)?,
                        input: end(l.input_node_id, l.input_port_id)?,
                        deadline,
                    },
                ))
            })
            .collect()
    }

    pub(super) fn resolve_end(&self, end: &RelinkEnd, direction: PortDirection) -> Option<ObjectId> {
        let node_id = match end.instance_id {
            Some(iid) => self.plugin_node_id(iid)?,
            None => match self.graph.get_node(end.node_id) {
                Some(n) if n.name == end.node_name => n.id,
                _ => self.graph.find_node_id_by_name(&end.node_name)?,
            },
        };
        let ports = match direction {
            PortDirection::Output => self.graph.get_output_ports(node_id),
            PortDirection::Input => self.graph.get_input_ports(node_id),
        };
        ports
            .into_iter()
            .find(|p| p.name == end.port_name)
            .map(|p| p.id)
    }

    pub(super) fn resolve_relinks(&self, now: Instant) {
        if self.relinks.borrow().is_empty() {
            return;
        }
        let relinks = std::mem::take(&mut *self.relinks.borrow_mut());
        let mut keep = Vec::new();
        for r in relinks {
            let out = self.resolve_end(&r.output, PortDirection::Output);
            let inp = self.resolve_end(&r.input, PortDirection::Input);
            match (out, inp) {
                (Some(out), Some(inp)) => {
                    if self.graph.find_link(out, inp).is_none() {
                        log::info!(
                            "Re-linking {}:{} -> {}:{}",
                            r.output.node_name,
                            r.output.port_name,
                            r.input.node_name,
                            r.input.port_name
                        );
                        create_link(&self.graph, &self.core, out, inp);
                    }
                }
                _ if now >= r.deadline => {
                    log::warn!(
                        "Giving up re-linking {}:{} -> {}:{}",
                        r.output.node_name,
                        r.output.port_name,
                        r.input.node_name,
                        r.input.port_name
                    );
                }
                _ => keep.push(r),
            }
        }
        self.relinks.borrow_mut().extend(keep);
    }
}

pub(super) fn is_allowed_same_node_link(output: &Port, input: &Port) -> bool {
    matches!(
        (&output.port_group, &input.port_group),
        (Some(a), Some(b)) if a != b
    )
}

pub(super) fn create_link(
    graph: &Arc<GraphState>,
    core: &CoreRc,
    output_port_id: ObjectId,
    input_port_id: ObjectId,
) {
    let Some((output_port, input_port)) = linkable_ports(graph, output_port_id, input_port_id)
    else {
        return;
    };

    log::debug!(
        "Creating link: port {} ({:?}, {:?}) -> port {} ({:?}, {:?})",
        output_port_id,
        output_port.name,
        output_port.media_type,
        input_port_id,
        input_port.name,
        input_port.media_type,
    );

    let props = pipewire::properties::properties! {
        *pipewire::keys::LINK_OUTPUT_NODE => output_port.node_id.to_string(),
        *pipewire::keys::LINK_OUTPUT_PORT => output_port_id.to_string(),
        *pipewire::keys::LINK_INPUT_NODE => input_port.node_id.to_string(),
        *pipewire::keys::LINK_INPUT_PORT => input_port_id.to_string(),
        *pipewire::keys::OBJECT_LINGER => "true",
    };

    if let Err(e) = core.create_object::<PwLink>("link-factory", &props) {
        log::error!("Failed to create link: {}", e);
    }
}

fn linkable_ports(
    graph: &Arc<GraphState>,
    output_port_id: ObjectId,
    input_port_id: ObjectId,
) -> Option<(Port, Port)> {
    let output_port = match graph.get_port(output_port_id) {
        Some(p) if p.direction == PortDirection::Output => p,
        _ => {
            log::warn!("Invalid output port {}", output_port_id);
            return None;
        }
    };

    let input_port = match graph.get_port(input_port_id) {
        Some(p) if p.direction == PortDirection::Input => p,
        _ => {
            log::warn!("Invalid input port {}", input_port_id);
            return None;
        }
    };

    if output_port.node_id == input_port.node_id
        && !is_allowed_same_node_link(&output_port, &input_port)
    {
        log::warn!(
            "Rejected self-loop: port {} and port {} belong to the same node {}",
            output_port_id,
            input_port_id,
            output_port.node_id
        );
        return None;
    }

    if let (Some(out_mt), Some(in_mt)) = (output_port.media_type, input_port.media_type)
        && out_mt != in_mt
    {
        log::warn!(
            "Rejected media type mismatch: port {} ({:?}, {:?}) -> port {} ({:?}, {:?})",
            output_port_id,
            output_port.name,
            out_mt,
            input_port_id,
            input_port.name,
            in_mt,
        );
        return None;
    }

    Some((output_port, input_port))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(group: Option<&str>) -> Port {
        Port {
            id: 1,
            node_id: 1,
            name: "p".into(),
            direction: PortDirection::Output,
            media_type: Some(MediaType::Midi),
            channel: None,
            physical_index: None,
            port_group: group.map(String::from),
            port_alias: None,
        }
    }

    #[test]
    fn same_node_links_need_distinct_port_groups() {
        assert!(!is_allowed_same_node_link(&port(None), &port(None)));
        assert!(!is_allowed_same_node_link(
            &port(Some("a")),
            &port(Some("a"))
        ));
        assert!(!is_allowed_same_node_link(&port(Some("a")), &port(None)));
        assert!(is_allowed_same_node_link(
            &port(Some("a")),
            &port(Some("b"))
        ));
    }
}
