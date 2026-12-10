use lilv::port::{FloatRanges, Port};

use super::*;

pub struct Lv2PortClassification {
    pub ports: Vec<Lv2PortInfo>,
    pub audio_inputs: usize,
    pub audio_outputs: usize,
    pub control_inputs: usize,
    pub control_outputs: usize,
}

impl Lv2PortClassification {
    fn add(&mut self, port: Lv2PortInfo) {
        match port.port_type {
            Lv2PortType::AudioInput => self.audio_inputs += 1,
            Lv2PortType::AudioOutput => self.audio_outputs += 1,
            Lv2PortType::ControlInput => self.control_inputs += 1,
            Lv2PortType::ControlOutput => self.control_outputs += 1,
            Lv2PortType::AtomInput | Lv2PortType::AtomOutput => {}
        }
        self.ports.push(port);
    }
}

struct PortRoles {
    is_input: bool,
    is_output: bool,
    is_audio: bool,
    is_control: bool,
    is_atom: bool,
    is_cv: bool,
}

impl PortRoles {
    fn port_type(&self) -> Option<Lv2PortType> {
        let is_signal = self.is_audio || self.is_cv;
        if is_signal && self.is_input {
            Some(Lv2PortType::AudioInput)
        } else if is_signal && self.is_output {
            Some(Lv2PortType::AudioOutput)
        } else if self.is_control && self.is_input {
            Some(Lv2PortType::ControlInput)
        } else if self.is_control && self.is_output {
            Some(Lv2PortType::ControlOutput)
        } else if self.is_atom && self.is_input {
            Some(Lv2PortType::AtomInput)
        } else if self.is_atom && self.is_output {
            Some(Lv2PortType::AtomOutput)
        } else {
            None
        }
    }
}

struct PortNodes {
    input_class: Node,
    output_class: Node,
    audio_class: Node,
    control_class: Node,
    atom_class: Node,
    cv_class: Node,
    toggled_prop: Node,
    integer_prop: Node,
    enumeration_prop: Node,
    logarithmic_prop: Node,
}

impl PortNodes {
    fn new(world: &World) -> Self {
        Self {
            input_class: world.new_uri("http://lv2plug.in/ns/lv2core#InputPort"),
            output_class: world.new_uri("http://lv2plug.in/ns/lv2core#OutputPort"),
            audio_class: world.new_uri("http://lv2plug.in/ns/lv2core#AudioPort"),
            control_class: world.new_uri("http://lv2plug.in/ns/lv2core#ControlPort"),
            atom_class: world.new_uri("http://lv2plug.in/ns/ext/atom#AtomPort"),
            cv_class: world.new_uri("http://lv2plug.in/ns/lv2core#CVPort"),
            toggled_prop: world.new_uri("http://lv2plug.in/ns/lv2core#toggled"),
            integer_prop: world.new_uri("http://lv2plug.in/ns/lv2core#integer"),
            enumeration_prop: world.new_uri("http://lv2plug.in/ns/lv2core#enumeration"),
            logarithmic_prop: world.new_uri("http://lv2plug.in/ns/ext/port-props#logarithmic"),
        }
    }

    fn roles(&self, port: &Port) -> PortRoles {
        PortRoles {
            is_input: port.is_a(&self.input_class),
            is_output: port.is_a(&self.output_class),
            is_audio: port.is_a(&self.audio_class),
            is_control: port.is_a(&self.control_class),
            is_atom: port.is_a(&self.atom_class),
            is_cv: port.is_a(&self.cv_class),
        }
    }

    fn describe(&self, index: usize, port: &Port, port_range: &FloatRanges) -> Option<Lv2PortInfo> {
        let symbol = port
            .symbol()
            .and_then(|s| s.as_str().map(String::from))
            .unwrap_or_else(|| format!("port_{}", index));

        let name = port
            .name()
            .and_then(|n| n.as_str().map(String::from))
            .unwrap_or_else(|| symbol.clone());

        let roles = self.roles(port);
        let Some(port_type) = roles.port_type() else {
            log::debug!("LV2 port {} ('{}') has an unsupported class", index, symbol);
            return None;
        };

        let PortRoles {
            is_input,
            is_control,
            ..
        } = roles;
        let is_toggle = is_control && is_input && port.has_property(&self.toggled_prop);
        let is_stepped = is_control
            && (port.has_property(&self.integer_prop) || port.has_property(&self.enumeration_prop));
        let step_count = if is_stepped && port_range.max > port_range.min {
            (port_range.max - port_range.min).round() as u32
        } else {
            0
        };
        let is_logarithmic = is_control && port.has_property(&self.logarithmic_prop);

        Some(Lv2PortInfo {
            index,
            symbol,
            name,
            port_type,
            default_value: if is_control {
                resolve_control_default(port_range.default, port_range.min, port_range.max)
            } else {
                port_range.default
            },
            min_value: port_range.min,
            max_value: port_range.max,
            is_toggle,
            step_count,
            is_logarithmic,
        })
    }
}

pub fn classify_lv2_ports(
    world: &World,
    plugin: &lilv::plugin::Plugin,
) -> Option<Lv2PortClassification> {
    let nodes = PortNodes::new(world);
    let mut classification = Lv2PortClassification {
        ports: Vec::new(),
        audio_inputs: 0,
        audio_outputs: 0,
        control_inputs: 0,
        control_outputs: 0,
    };

    let port_ranges = plugin.port_ranges_float();

    for (i, port_range) in port_ranges.iter().enumerate() {
        let port = plugin.port_by_index(i)?;
        if let Some(info) = nodes.describe(i, &port, port_range) {
            classification.add(info);
        }
    }

    Some(classification)
}
