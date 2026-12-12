use super::*;

impl ClapPluginInstance {
    /// # Safety
    /// Loads and runs foreign plugin code. Call only from the main thread, and only with a path to a plugin library that is safe to load into this process.
    pub unsafe fn new(
        clap_path: &str,
        plugin_id: &str,
        plugin_info: &PluginInfo,
        sample_rate: f64,
        state: Option<&[u8]>,
    ) -> Option<Self> {
        unsafe {
            threading::set_main_thread();

            let c_path = CString::new(clap_path).ok()?;
            let library = ClapLibrary::open(clap_path, &c_path)?;
            let factory = library.plugin_factory()?;
            let (mut host_data, host_box) = new_host();

            let c_id = CString::new(plugin_id).ok()?;
            let plugin_ptr = create_plugin(factory, &host_box, plugin_id, &c_id)?;
            host_data.plugin = plugin_ptr;
            init_plugin(plugin_ptr, plugin_id)?;

            let state_ext = restore_state(plugin_ptr, plugin_id, state);
            let ports = query_port_layout(plugin_ptr, plugin_info);
            let controls = setup_params(plugin_ptr);
            activate_plugin(plugin_ptr, plugin_id, sample_rate)?;

            let rt = RtState::new(
                &ports.input_port_channels,
                &ports.output_port_channels,
                controls.last_applied,
            );

            Some(Self {
                plugin: plugin_ptr,
                _host_box: host_box,
                host_data,
                display_name: plugin_info.name.clone(),
                audio_input_channels: ports.audio_input_channels,
                audio_output_channels: ports.audio_output_channels,
                has_midi_in: ports.has_midi_in,
                midi_output_names: ports.midi_output_names,
                input_port_channels: ports.input_port_channels,
                output_port_channels: ports.output_port_channels,
                params: controls.params,
                id_index: controls.id_index,
                cookies: controls.cookies,
                params_ext: controls.params_ext,
                state_ext,
                port_updates: controls.port_updates,
                bypassed: AtomicBool::new(false),
                sample_rate,
                activated: Cell::new(true),
                parked: Cell::new(false),
                latency: Cell::new(None),
                gate: RtGate::new(),
                process_count: AtomicU64::new(0),
                host_param_dirty: AtomicBool::new(false),
                last_seen_process_count: Cell::new(0),
                last_process_change: Cell::new(Instant::now()),
                rt: RtZone::new(rt),
                _library: library,
            })
        }
    }
}

unsafe fn create_plugin(
    factory: &clap_sys::factory::plugin_factory::clap_plugin_factory,
    host: &clap_host,
    plugin_id: &str,
    c_id: &CStr,
) -> Option<*const clap_plugin> {
    unsafe {
        let plugin_ptr = factory.create_plugin?(factory, host, c_id.as_ptr());
        if plugin_ptr.is_null() {
            log::error!("CLAP: create_plugin failed for {}", plugin_id);
            return None;
        }
        Some(plugin_ptr)
    }
}

unsafe fn init_plugin(plugin_ptr: *const clap_plugin, plugin_id: &str) -> Option<()> {
    unsafe {
        let plugin_ref = &*plugin_ptr;
        if let Some(init_fn) = plugin_ref.init
            && !init_fn(plugin_ptr)
        {
            log::error!("CLAP: plugin init failed for {}", plugin_id);
            destroy_plugin(plugin_ptr);
            return None;
        }
        Some(())
    }
}

unsafe fn activate_plugin(
    plugin_ptr: *const clap_plugin,
    plugin_id: &str,
    sample_rate: f64,
) -> Option<()> {
    unsafe {
        let plugin_ref = &*plugin_ptr;
        let activated = match plugin_ref.activate {
            Some(activate) => activate(plugin_ptr, sample_rate, 1, MAX_BLOCK as u32),
            None => true,
        };
        if !activated {
            log::error!("CLAP: activate failed for {}", plugin_id);
            destroy_plugin(plugin_ptr);
            return None;
        }
        Some(())
    }
}

unsafe fn destroy_plugin(plugin_ptr: *const clap_plugin) {
    unsafe {
        let plugin_ref = &*plugin_ptr;
        crate::clap::ui::remove_plugin_callbacks(plugin_ptr);
        if let Some(destroy) = plugin_ref.destroy {
            destroy(plugin_ptr);
        }
        crate::clap::ui::remove_plugin_callbacks(plugin_ptr);
    }
}
