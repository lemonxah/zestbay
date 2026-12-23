use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    Ungoverned,
    Authorized,
    Unauthorized,
}

#[derive(Default)]
struct Changes {
    commands: Vec<PwCommand>,
    requested: HashSet<(ObjectId, ObjectId)>,
}

impl Changes {
    fn connect(&mut self, pair: (ObjectId, ObjectId)) {
        if self.requested.insert(pair) {
            self.commands.push(PwCommand::Connect {
                output_port_id: pair.0,
                input_port_id: pair.1,
            });
        }
    }
}

impl PatchbayManager {
    pub fn scan(&mut self) -> Vec<PwCommand> {
        if !self.enabled {
            return Vec::new();
        }
        let settling = self.midi.take_settling();
        if self.rules.is_empty() && self.default_target.is_none() && !self.midi.is_set() {
            return Vec::new();
        }

        self.refresh_target_ids();
        self.clean_incompatible_mappings();

        let mut changes = Changes::default();
        let nodes = self.graph.get_all_nodes();

        let mut wanted = self.wanted_connections(&nodes);
        if self.midi.is_set() {
            self.want_default_midi(&nodes, settling, &mut wanted);
        }
        self.connect_wanted(wanted, &mut changes);

        let now = Instant::now();
        self.expire_recent_destroys(now);
        self.remove_unwanted_links(&nodes, now, &mut changes);

        changes.commands
    }

    fn wanted_connections(&self, nodes: &[Node]) -> Vec<(ObjectId, ObjectId)> {
        let mut wanted: Vec<(ObjectId, ObjectId)> = Vec::new();

        for node in nodes {
            if !node.ready {
                continue;
            }

            if !Self::is_routable_node(node) {
                continue;
            }

            let output_ports = self.graph.get_output_ports(node.id);
            if output_ports.is_empty() {
                continue;
            }

            let routing = self.routing_for(node, nodes);

            if routing.routes.is_empty() {
                if routing.awaiting {
                    continue;
                }
                self.want_default_target(node, nodes, &output_ports, &mut wanted);
            } else {
                for route in &routing.routes {
                    wanted.extend(self.generate_connections(
                        &route.port_mappings,
                        route.target,
                        &output_ports,
                    ));
                }
            }
        }

        wanted
    }

    fn want_default_target(
        &self,
        node: &Node,
        nodes: &[Node],
        output_ports: &[Port],
        wanted: &mut Vec<(ObjectId, ObjectId)>,
    ) {
        if node.node_type == Some(NodeType::StreamOutput)
            && let Some(target) = self.default_target_node(nodes, node.id)
        {
            let target_ports = self.graph.get_input_ports(target.id);
            for source_port in output_ports {
                if let Some(target_port) =
                    self.find_matching_port(source_port, &target_ports)
                {
                    wanted.push((source_port.id, target_port.id));
                }
            }
        }
    }

    fn connect_wanted(&self, wanted: Vec<(ObjectId, ObjectId)>, changes: &mut Changes) {
        for (logical_out, logical_in) in wanted {
            if self.ports_blocked(logical_out, logical_in) {
                continue;
            }
            let pair = (
                self.physical_port(logical_out),
                self.physical_port(logical_in),
            );
            if self.graph.find_link(pair.0, pair.1).is_some() {
                continue;
            }
            let rerouted = pair != (logical_out, logical_in);
            if rerouted
                && !self.exclusive
                && self.graph.find_link(logical_out, logical_in).is_some()
            {
                continue;
            }
            if rerouted && self.ports_blocked(pair.0, pair.1) {
                continue;
            }
            changes.connect(pair);
        }
    }

    fn expire_recent_destroys(&mut self, now: Instant) {
        self.recent_destroys.retain(|_, times| {
            times.retain(|t| now.duration_since(*t) < DESTROY_WINDOW);
            !times.is_empty()
        });
    }

    fn remove_unwanted_links(&mut self, nodes: &[Node], now: Instant, changes: &mut Changes) {
        let links = self.graph.get_all_links();
        for link in &links {
            let blocked = self.link_blocked(link);
            let verdict = if self.exclusive {
                self.link_verdict(link, nodes)
            } else {
                Verdict::Ungoverned
            };
            let reroute = !blocked
                && verdict == Verdict::Authorized
                && self.skips_redirect(link.output_port_id, link.input_port_id);
            if !blocked && verdict != Verdict::Unauthorized && !reroute {
                continue;
            }
            if !self.allow_destroy(link, now) {
                continue;
            }
            if reroute {
                self.connect_through_redirect(link, changes);
            }
            changes.commands.push(PwCommand::Disconnect { link_id: link.id });
        }
    }

    fn allow_destroy(&mut self, link: &Link, now: Instant) -> bool {
        let key = (link.output_port_id, link.input_port_id);
        let times = self.recent_destroys.entry(key).or_default();
        if times.len() >= MAX_DESTROYS_PER_WINDOW {
            if times.len() == MAX_DESTROYS_PER_WINDOW {
                log::warn!(
                    "Patchbay: link {} -> {} keeps being re-created; \
                     not removing it again for {}s",
                    link.output_port_id,
                    link.input_port_id,
                    DESTROY_WINDOW.as_secs(),
                );
                times.push(now);
            }
            return false;
        }
        times.push(now);
        true
    }

    fn connect_through_redirect(&self, link: &Link, changes: &mut Changes) {
        let pair = (
            self.physical_port(link.output_port_id),
            self.physical_port(link.input_port_id),
        );
        if self.graph.find_link(pair.0, pair.1).is_none()
            && !self.ports_blocked(pair.0, pair.1)
        {
            changes.connect(pair);
        }
    }

    fn link_verdict(&self, link: &Link, nodes: &[Node]) -> Verdict {
        if self.is_redirect_internal(link.output_port_id, link.input_port_id)
            || self.standby_ports.contains(&link.output_port_id)
            || self.standby_ports.contains(&link.input_port_id)
        {
            return Verdict::Ungoverned;
        }
        let physical = self.pair_verdict(link.output_port_id, link.input_port_id, nodes);
        let logical_pair = (
            self.logical_port(link.output_port_id),
            self.logical_port(link.input_port_id),
        );
        if logical_pair == (link.output_port_id, link.input_port_id) {
            return physical;
        }
        let logical = self.pair_verdict(logical_pair.0, logical_pair.1, nodes);
        if physical == Verdict::Authorized || logical == Verdict::Authorized {
            Verdict::Authorized
        } else if physical == Verdict::Unauthorized || logical == Verdict::Unauthorized {
            Verdict::Unauthorized
        } else {
            Verdict::Ungoverned
        }
    }

    fn pair_verdict(
        &self,
        output_port_id: ObjectId,
        input_port_id: ObjectId,
        nodes: &[Node],
    ) -> Verdict {
        let (Some(out_p), Some(in_p)) = (
            self.graph.get_port(output_port_id),
            self.graph.get_port(input_port_id),
        ) else {
            return Verdict::Ungoverned;
        };
        let (Some(source_node), Some(target_node)) = (
            self.graph.get_node(out_p.node_id),
            self.graph.get_node(in_p.node_id),
        ) else {
            return Verdict::Ungoverned;
        };

        if !Self::is_routable_node(&source_node) || !Self::is_routable_node(&target_node) {
            return Verdict::Ungoverned;
        }
        if Self::is_subgraph_internal(&source_node, &target_node) {
            return Verdict::Ungoverned;
        }

        if self.is_default_midi_link(&source_node, &out_p, &in_p) {
            return Verdict::Ungoverned;
        }

        let routing = self.routing_for(&source_node, nodes);

        if routing.routes.is_empty() && routing.awaiting {
            return Verdict::Unauthorized;
        }
        if routing.routes.is_empty() {
            if source_node.node_type != Some(NodeType::StreamOutput) {
                return Verdict::Ungoverned;
            }
            return match self.default_target_node(nodes, source_node.id) {
                Some(d) if d.id == target_node.id => Verdict::Authorized,
                Some(_) => Verdict::Unauthorized,
                None => Verdict::Ungoverned,
            };
        }

        let authorized = routing.routes.iter().any(|route| {
            route.target.id == target_node.id
                && covers_ports(&route.port_mappings, &out_p.name, &in_p.name)
        }) || self.rules.iter().any(|rule| {
            rule.enabled
                && !rule.is_block()
                && rule.matches_source(&source_node)
                && rule.matches_target(&target_node)
                && rule.covers_ports(&out_p.name, &in_p.name)
        });

        if authorized {
            Verdict::Authorized
        } else {
            Verdict::Unauthorized
        }
    }
}

fn covers_ports(port_mappings: &[PortMapping], output_port_name: &str, input_port_name: &str) -> bool {
    port_mappings.is_empty()
        || port_mappings
            .iter()
            .any(|m| m.output_port_name == output_port_name && m.input_port_name == input_port_name)
}
