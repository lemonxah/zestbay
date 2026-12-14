use super::*;

unsafe fn instantiate_plugin(
    plugin: &lilv::plugin::Plugin,
    sample_rate: f64,
    feature_set: &FeatureSet,
) -> Option<lilv::instance::Instance> {
    let features_v3 = feature_set.list();
    let features = unsafe {
        std::mem::transmute::<Vec<&lv2_raw::core::LV2Feature>, Vec<_>>(features_v3)
    };

    log::debug!("LV2 new: calling plugin.instantiate()");
    let instance = unsafe { plugin.instantiate(sample_rate, features) }?;
    log::debug!("LV2 new: instantiate() returned OK");
    Some(instance)
}

unsafe fn activate_plugin(
    instance: lilv::instance::Instance,
    lv2_handle: *mut c_void,
    sample_rate: f64,
) -> lilv::instance::ActiveInstance {
    log::debug!("LV2 new: calling activate()");
    let active_instance = unsafe { instance.activate() };
    log::debug!("LV2 new: activate() completed");

    if let Ok(mut rates) = handle_sample_rates().lock() {
        rates.insert(lv2_handle as usize, sample_rate);
    }
    active_instance
}

impl Lv2PluginInstance {
    /// # Safety
    /// Instantiates and activates foreign plugin code; `plugin` must come from `world`, and this must be called from the main thread.
    pub unsafe fn new(
        world: &lilv::World,
        plugin: &lilv::plugin::Plugin,
        plugin_info: &Lv2PluginInfo,
        sample_rate: f64,
        block_length: u32,
        urid_mapper: &Arc<UridMapper>,
    ) -> Option<Self> {
        let id = next_instance_id();
        let atom_sequence_urid = urid_mapper.map(ATOM_SEQUENCE_URI);
        let atom_chunk_urid = urid_mapper.map(ATOM_CHUNK_URI);
        let midi_event_urid = urid_mapper.map(MIDI_EVENT_URI);

        let (support, feature_set) =
            HostSupport::new(plugin_info, id, sample_rate, block_length, urid_mapper);
        let mut instance = unsafe { instantiate_plugin(plugin, sample_rate, &feature_set) }?;

        let mut ports = PortLayout::from_info(world, plugin, plugin_info);
        let memory = unsafe {
            ports.connect(
                &mut instance,
                world,
                plugin,
                plugin_info,
                atom_sequence_urid,
                atom_chunk_urid,
            )
        };
        let port_updates = ports.port_updates();
        let latency_slot = plugin
            .latency_port_index()
            .and_then(|index| ports.control_outputs.iter().position(|p| p.index == index));

        let lv2_handle = instance.handle();
        let extensions = unsafe {
            Extensions::query(&instance, lv2_handle, plugin_info, support.worker_setup)
        };
        let active_instance = unsafe { activate_plugin(instance, lv2_handle, sample_rate) };

        Some(Self {
            id,
            rt: crate::plugin::filter::RtZone::new(Lv2Rt {
                instance: active_instance,
                worker: extensions.worker,
                control_in_mem: memory.control_in_mem,
                control_out_mem: memory.control_out_mem,
                dummy_audio_in: memory.dummy_audio_in,
                dummy_audio_out: memory.dummy_audio_out,
                atom_in_bufs: ports.atom_in_bufs,
                atom_out_bufs: ports.atom_out_bufs,
                position_buf: [0; position::POSITION_EVENT_LEN],
            }),
            _unused_worker_setup: extensions.unused_worker_setup,
            _lilv_plugin: plugin.clone(),
            _urid_map: support.urid_map,
            _urid_unmap: support.urid_unmap,
            _log_setup: support.log_setup,
            _options_setup: support.options_setup,
            state_path_setup: support.state_path_setup,
            _host_features: support.host_features,
            _dummy_ports: memory.dummy_ports,
            plugin_uri: plugin_info.uri.clone(),
            display_name: plugin_info.name.clone(),
            audio_input_indices: ports.audio_input_indices,
            audio_output_indices: ports.audio_output_indices,
            control_inputs: ports.control_inputs,
            control_outputs: ports.control_outputs,
            midi_output_names: ports.midi_output_names,
            midi_out_slots: ports.midi_out_slots,
            latency_slot,
            port_updates,
            atom_sequence_urid,
            atom_chunk_urid,
            midi_event_urid,
            position: position::PositionWriter::new(|uri| urid_mapper.map(uri)),
            sends_position: ports.position_ports.iter().any(|&p| p),
            position_ports: ports.position_ports.into_boxed_slice(),
            time_controls: ports.time_controls.into_boxed_slice(),
            bypassed: AtomicBool::new(false),
            sample_rate,
            state_iface: extensions.state_iface,
            lv2_handle,
            extension_data_fn: extensions.extension_data_fn,
            urid_mapper: urid_mapper.clone(),
        })
    }
}
