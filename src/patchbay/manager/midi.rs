use super::*;

const FIRST_APP_CLIENT: u32 = 128;

pub(super) struct DefaultMidi {
    device: Option<String>,
    settling: bool,
    was_settling: bool,
    known_ports: HashSet<ObjectId>,
    known_plugins: HashSet<String>,
    spoken_for: HashSet<ObjectId>,
    made: HashSet<(ObjectId, ObjectId)>,
}

impl Default for DefaultMidi {
    fn default() -> Self {
        Self {
            device: None,
            settling: false,
            was_settling: true,
            known_ports: HashSet::new(),
            known_plugins: HashSet::new(),
            spoken_for: HashSet::new(),
            made: HashSet::new(),
        }
    }
}

impl DefaultMidi {
    pub(super) fn is_set(&self) -> bool {
        self.device.is_some()
    }

    pub(super) fn take_settling(&mut self) -> bool {
        std::mem::replace(&mut self.was_settling, self.settling) || self.settling
    }
}

struct Receiver {
    port: Port,
    plugin: Option<String>,
}

fn is_midi(port: &Port) -> bool {
    port.media_type == Some(MediaType::Midi)
}

fn belongs_to_an_app(port: &Port) -> bool {
    port.port_group
        .as_deref()
        .and_then(|group| group.strip_prefix("client_"))
        .and_then(|client| client.parse::<u32>().ok())
        .is_some_and(|client| client >= FIRST_APP_CLIENT)
}

impl PatchbayManager {
    pub fn set_default_midi(&mut self, device: Option<String>) {
        self.midi.device = device;
        self.know_running_midi();
    }

    pub fn know_running_midi(&mut self) {
        let nodes = self.graph.get_all_nodes();
        self.know_midi(self.midi_receivers(&nodes));
        self.midi.was_settling = self.midi.settling;
    }

    pub fn set_midi_state(&mut self, settling: bool, spoken_for: HashSet<ObjectId>) {
        self.midi.settling = settling;
        self.midi.spoken_for = spoken_for;
    }

    pub fn expect_midi_to_return(&mut self) {
        self.midi.was_settling = true;
    }

    pub fn forget_midi_plugin(&mut self, name: &str) {
        self.midi.known_plugins.remove(name);
    }

    pub(super) fn rename_midi_plugin(&mut self, old: &str, new: &str) {
        if self.midi.known_plugins.remove(old) {
            self.midi.known_plugins.insert(new.to_string());
        }
    }

    pub fn midi_devices(&self) -> Vec<(String, Node)> {
        let mut devices: Vec<(String, Node)> = Vec::new();
        for node in self.graph.get_all_nodes().iter().filter(|n| n.ready && n.media_type == Some(MediaType::Midi)) {
            for port in self.graph.get_output_ports(node.id).iter().filter(|p| is_midi(p)) {
                let name = self.midi_device_of(node, port);
                if !devices.iter().any(|(known, _)| *known == name) {
                    devices.push((name, node.clone()));
                }
            }
        }
        devices
    }

    fn midi_device_of(&self, node: &Node, port: &Port) -> String {
        port.port_group
            .as_ref()
            .filter(|_| node.is_bridge)
            .and_then(|group| self.graph.get_bridge_port_groups(node.id).remove(group))
            .unwrap_or_else(|| node.display_name().to_string())
    }

    fn default_midi_port(&self, nodes: &[Node]) -> Option<Port> {
        let device = self.midi.device.as_deref()?;
        nodes.iter().filter(|n| n.ready).find_map(|node| {
            let ports = self.graph.get_output_ports(node.id);
            ports.into_iter().find(|p| is_midi(p) && self.midi_device_of(node, p) == device)
        })
    }

    fn midi_receivers(&self, nodes: &[Node]) -> Vec<Receiver> {
        let mut receivers = Vec::new();
        for node in nodes.iter().filter(|n| n.ready && n.subgraph.is_none() && n.vdev_id.is_none()) {
            if !Self::is_routable_node(node) {
                continue;
            }
            let ports = self.graph.get_input_ports(node.id);
            let is_plugin = node.node_type == Some(NodeType::Plugin);
            if is_plugin && ports.iter().any(|p| p.media_type == Some(MediaType::Audio)) {
                continue;
            }
            let plugin = is_plugin.then(|| node.display_name().to_string());
            receivers.extend(
                ports
                    .into_iter()
                    .filter(|p| is_midi(p) && (!node.is_bridge || belongs_to_an_app(p)))
                    .map(|port| Receiver { port, plugin: plugin.clone() }),
            );
        }
        receivers
    }

    fn know_midi(&mut self, receivers: Vec<Receiver>) -> Vec<Port> {
        let present: HashSet<ObjectId> = receivers.iter().map(|r| r.port.id).collect();
        self.midi.known_ports.retain(|id| present.contains(id));
        self.midi.made.retain(|(_, input)| present.contains(input));
        let mut new_ports = Vec::new();
        let mut names = HashSet::new();
        for Receiver { port, plugin } in receivers {
            if !self.midi.known_ports.insert(port.id) {
                continue;
            }
            if plugin.as_ref().is_none_or(|name| !self.midi.known_plugins.contains(name)) {
                new_ports.push(port);
            }
            names.extend(plugin);
        }
        self.midi.known_plugins.extend(names);
        new_ports
    }

    pub(super) fn want_default_midi(&mut self, nodes: &[Node], settling: bool, wanted: &mut Vec<(ObjectId, ObjectId)>) {
        let receivers = self.midi_receivers(nodes);
        if settling {
            self.know_midi(receivers);
            return;
        }
        let Some(source) = self.default_midi_port(nodes) else {
            return;
        };
        let links = self.graph.get_all_links();
        let fed: HashSet<ObjectId> =
            links.iter().map(|l| l.input_port_id).chain(wanted.iter().map(|(_, input)| *input)).collect();
        for port in self.know_midi(receivers) {
            let itself = port.node_id == source.node_id && port.port_group == source.port_group;
            if itself || fed.contains(&port.id) || self.midi.spoken_for.contains(&port.id) {
                continue;
            }
            log::info!("New MIDI input {} takes the default MIDI device {}", port.name, source.name);
            self.midi.made.insert((source.id, port.id));
            wanted.push((source.id, port.id));
        }
    }

    pub(super) fn is_default_midi_link(&self, source: &Node, output: &Port, input: &Port) -> bool {
        if !is_midi(output) || !is_midi(input) {
            return false;
        }
        self.midi.made.contains(&(output.id, input.id))
            || self.midi.device.as_ref().is_some_and(|device| self.midi_device_of(source, output) == *device)
    }
}
