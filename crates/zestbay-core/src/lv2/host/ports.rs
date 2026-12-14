use super::*;

#[derive(Default)]
pub(super) struct PortLayout {
    pub(super) audio_input_indices: Vec<usize>,
    pub(super) audio_output_indices: Vec<usize>,
    pub(super) control_inputs: Vec<ControlPort>,
    pub(super) control_outputs: Vec<ControlPort>,
    pub(super) atom_in_bufs: Vec<AtomBuf>,
    pub(super) atom_out_bufs: Vec<AtomBuf>,
    pub(super) midi_output_names: Vec<String>,
    pub(super) midi_out_slots: Vec<usize>,
    pub(super) position_ports: Vec<bool>,
    pub(super) time_controls: Vec<(usize, position::TimeControl)>,
}

pub(super) struct PortMemory {
    pub(super) control_in_mem: Box<[f32]>,
    pub(super) control_out_mem: Box<[f32]>,
    pub(super) dummy_audio_in: Box<[f32]>,
    pub(super) dummy_audio_out: Box<[f32]>,
    pub(super) dummy_ports: Vec<Box<[u64]>>,
}

fn control_input(port_info: &Lv2PortInfo) -> ControlPort {
    let default = crate::lv2::scanner::resolve_control_default(
        port_info.default_value,
        port_info.min_value,
        port_info.max_value,
    );
    ControlPort {
        index: port_info.index,
        symbol: port_info.symbol.clone(),
        name: port_info.name.clone(),
        value: default,
        min: port_info.min_value,
        max: port_info.max_value,
        default,
        is_toggle: port_info.is_toggle,
        step_count: port_info.step_count,
        is_logarithmic: port_info.is_logarithmic,
    }
}

fn control_output(port_info: &Lv2PortInfo) -> ControlPort {
    ControlPort {
        index: port_info.index,
        symbol: port_info.symbol.clone(),
        name: port_info.name.clone(),
        value: 0.0,
        min: port_info.min_value,
        max: port_info.max_value,
        default: port_info.default_value,
        is_toggle: port_info.is_toggle,
        step_count: port_info.step_count,
        is_logarithmic: port_info.is_logarithmic,
    }
}

impl PortLayout {
    pub(super) fn from_info(
        world: &lilv::World,
        plugin: &lilv::plugin::Plugin,
        plugin_info: &Lv2PluginInfo,
    ) -> Self {
        let mut layout = PortLayout::default();
        let midi_event_node = world.new_uri(MIDI_EVENT_URI);
        let position_node = world.new_uri(&position::position_uri());
        let designation_node = world.new_uri(position::LV2_DESIGNATION);

        for port_info in &plugin_info.ports {
            match port_info.port_type {
                Lv2PortType::AudioInput => {
                    layout.audio_input_indices.push(port_info.index);
                }
                Lv2PortType::AudioOutput => {
                    layout.audio_output_indices.push(port_info.index);
                }
                Lv2PortType::ControlInput => {
                    if let Some(control) = plugin
                        .port_by_index(port_info.index)
                        .and_then(|port| port.get(&designation_node))
                        .and_then(|node| node.as_uri().and_then(position::TimeControl::from_designation))
                    {
                        layout.time_controls.push((layout.control_inputs.len(), control));
                    }
                    layout.control_inputs.push(control_input(port_info));
                }
                Lv2PortType::ControlOutput => {
                    layout.control_outputs.push(control_output(port_info));
                }
                Lv2PortType::AtomInput => {
                    let port = plugin.port_by_index(port_info.index);
                    layout.position_ports.push(position::port_wants_position(
                        &plugin_info.uri,
                        port.as_ref(),
                        &position_node,
                    ));
                    layout.atom_in_bufs.push(AtomBuf::new(port_info.index, ATOM_BUF_SIZE));
                }
                Lv2PortType::AtomOutput => {
                    layout.add_atom_output(plugin, port_info, &midi_event_node);
                }
            }
        }
        layout
    }

    fn add_atom_output(
        &mut self,
        plugin: &lilv::plugin::Plugin,
        port_info: &Lv2PortInfo,
        midi_event_node: &lilv::node::Node,
    ) {
        let carries_midi = plugin
            .port_by_index(port_info.index)
            .is_some_and(|port| port.supports_event(midi_event_node));
        if carries_midi {
            self.midi_out_slots.push(self.atom_out_bufs.len());
            self.midi_output_names.push(port_info.name.clone());
        }
        self.atom_out_bufs.push(AtomBuf::new(port_info.index, ATOM_BUF_SIZE));
    }

    pub(super) unsafe fn connect(
        &mut self,
        instance: &mut lilv::instance::Instance,
        world: &lilv::World,
        plugin: &lilv::plugin::Plugin,
        plugin_info: &Lv2PluginInfo,
        atom_sequence_urid: u32,
        atom_chunk_urid: u32,
    ) -> PortMemory {
        let (control_in_mem, control_out_mem) = unsafe { self.connect_control_ports(instance) };
        let (dummy_audio_in, dummy_audio_out) = unsafe { self.connect_audio_ports(instance) };
        unsafe {
            self.connect_atom_ports(instance, atom_sequence_urid, atom_chunk_urid);
        }
        let dummy_ports =
            unsafe { connect_unsupported_ports(instance, world, plugin, plugin_info) };
        log::debug!("LV2 new: all ports connected");

        PortMemory {
            control_in_mem,
            control_out_mem,
            dummy_audio_in,
            dummy_audio_out,
            dummy_ports,
        }
    }

    unsafe fn connect_control_ports(
        &self,
        instance: &mut lilv::instance::Instance,
    ) -> (Box<[f32]>, Box<[f32]>) {
        let mut control_in_mem: Box<[f32]> = self.control_inputs.iter().map(|cp| cp.value).collect();
        let mut control_out_mem: Box<[f32]> = vec![0.0f32; self.control_outputs.len()].into();

        log::debug!(
            "LV2 new: connecting control ports ({} in, {} out)",
            self.control_inputs.len(),
            self.control_outputs.len()
        );
        for (cp, mem) in self.control_inputs.iter().zip(control_in_mem.iter_mut()) {
            unsafe {
                instance.connect_port_mut(cp.index, mem as *mut f32);
            }
        }
        for (cp, mem) in self.control_outputs.iter().zip(control_out_mem.iter_mut()) {
            unsafe {
                instance.connect_port_mut(cp.index, mem as *mut f32);
            }
        }
        (control_in_mem, control_out_mem)
    }

    unsafe fn connect_audio_ports(
        &self,
        instance: &mut lilv::instance::Instance,
    ) -> (Box<[f32]>, Box<[f32]>) {
        let mut dummy_audio_in: Box<[f32]> = vec![0.0f32; MAX_BLOCK].into();
        let mut dummy_audio_out: Box<[f32]> = vec![0.0f32; MAX_BLOCK].into();
        for &idx in &self.audio_input_indices {
            unsafe {
                instance.connect_port_mut(idx, dummy_audio_in.as_mut_ptr());
            }
        }
        for &idx in &self.audio_output_indices {
            unsafe {
                instance.connect_port_mut(idx, dummy_audio_out.as_mut_ptr());
            }
        }
        (dummy_audio_in, dummy_audio_out)
    }

    unsafe fn connect_atom_ports(
        &mut self,
        instance: &mut lilv::instance::Instance,
        atom_sequence_urid: u32,
        atom_chunk_urid: u32,
    ) {
        for ab in self.atom_in_bufs.iter_mut() {
            init_atom_input(ab.bytes_mut(), atom_sequence_urid);
            unsafe {
                instance.connect_port_mut(ab.port_index, ab.bytes_mut().as_mut_ptr());
            }
        }
        for ab in self.atom_out_bufs.iter_mut() {
            init_atom_output(ab.bytes_mut(), atom_chunk_urid);
            unsafe {
                instance.connect_port_mut(ab.port_index, ab.bytes_mut().as_mut_ptr());
            }
        }
    }

    pub(super) fn port_updates(&self) -> SharedPortUpdates {
        Arc::new(PortUpdates {
            control_inputs: self
                .control_inputs
                .iter()
                .map(|cp| PortSlot {
                    port_index: cp.index,
                    value: AtomicF32::new(cp.value),
                })
                .collect(),
            control_outputs: self
                .control_outputs
                .iter()
                .map(|cp| PortSlot {
                    port_index: cp.index,
                    value: AtomicF32::new(cp.value),
                })
                .collect(),
            atom_outputs: self
                .atom_out_bufs
                .iter()
                .map(|ab| AtomPortBuffer::new(ab.port_index))
                .collect(),
            atom_inputs: self
                .atom_in_bufs
                .iter()
                .map(|ab| AtomPortBuffer::new(ab.port_index))
                .collect(),
        })
    }
}

unsafe fn connect_unsupported_ports(
    instance: &mut lilv::instance::Instance,
    world: &lilv::World,
    plugin: &lilv::plugin::Plugin,
    plugin_info: &Lv2PluginInfo,
) -> Vec<Box<[u64]>> {
    let known: std::collections::HashSet<usize> =
        plugin_info.ports.iter().map(|p| p.index).collect();
    let control_class = world.new_uri("http://lv2plug.in/ns/lv2core#ControlPort");
    let mut dummy_ports: Vec<Box<[u64]>> = Vec::new();
    for idx in 0..plugin.ports_count() {
        if known.contains(&idx) {
            continue;
        }
        let is_control = plugin
            .port_by_index(idx)
            .is_some_and(|p| p.is_a(&control_class));
        let mut buf: Box<[u64]> = if is_control {
            vec![0u64; 1].into()
        } else {
            vec![0u64; DUMMY_PORT_BYTES / 8].into()
        };
        log::info!(
            "LV2 '{}': connecting unsupported port {} to a dummy {} buffer",
            plugin_info.name,
            idx,
            if is_control { "control" } else { "data" }
        );
        unsafe {
            instance.connect_port_mut(idx, buf.as_mut_ptr());
        }
        dummy_ports.push(buf);
    }
    dummy_ports
}
