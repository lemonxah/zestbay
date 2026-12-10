use super::*;

impl<P: FilterProcessor> FilterNode<P> {
    pub fn new(
        core: &CoreRc,
        config: FilterConfig,
        plugin_instance: Rc<P>,
        _event_tx: std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
    ) -> Result<Self, Box<dyn std::error::Error>> {
        let c_name = CString::new(config.display_name.as_str())?;
        let instance_id_str = config.instance_id.to_string();

        let is_passive = config.audio_inputs > 0
            && crate::plugin::PASSIVE_EFFECTS.load(std::sync::atomic::Ordering::Relaxed);

        let props = node_properties(&c_name, &instance_id_str, is_passive);

        let core_raw = core.as_raw_ptr();
        let filter = unsafe { pipewire::sys::pw_filter_new(core_raw, c_name.as_ptr(), props) };
        if filter.is_null() {
            return Err("Failed to create pw_filter".into());
        }

        let ports = unsafe { add_ports(filter, &config) };

        let cpu_slot =
            global_cpu_tracker().register(config.instance_id, config.display_name.clone());
        let (main, rt) = new_filter_halves(
            ports,
            config.has_midi_in,
            config.midi_outputs.len(),
            cpu_slot,
            config.enabled,
            config.hold,
        );

        let user_data = Box::into_raw(Box::new(FilterData {
            shared: main.shared.clone(),
            rt: UnsafeCell::new(rt),
            instance_ptr: Rc::as_ptr(&plugin_instance),
        }));

        let events = filter_events::<P>();
        let hook = unsafe { add_listener(filter, &events, user_data) };

        unsafe { connect_or_destroy(filter, user_data, config.instance_id) }?;

        log_created::<P>(&config);

        Ok(Self {
            filter,
            _hook: hook,
            _events: events,
            _user_data: user_data,
            _core: core.clone(),
            _instance: plugin_instance,
            main,
            instance_id: config.instance_id,
            display_name: config.display_name,
        })
    }
}

fn node_properties(
    c_name: &CString,
    instance_id_str: &str,
    is_passive: bool,
) -> *mut pipewire::sys::pw_properties {
    unsafe {
        let p = pipewire::sys::pw_properties_new(
            c_str(b"media.type\0"),
            c_str(b"Audio\0"),
            c_str(b"media.category\0"),
            c_str(b"Filter\0"),
            c_str(b"media.role\0"),
            c_str(b"DSP\0"),
            c_str(b"node.virtual\0"),
            c_str(b"true\0"),
            std::ptr::null::<std::os::raw::c_char>(),
        );
        if is_passive {
            let key = CString::new("node.passive").unwrap();
            let val = CString::new("true").unwrap();
            pipewire::sys::pw_properties_set(p, key.as_ptr(), val.as_ptr());
        }
        let key = CString::new("node.name").unwrap();
        let val = &c_name;
        pipewire::sys::pw_properties_set(p, key.as_ptr(), val.as_ptr());
        let key = CString::new("node.description").unwrap();
        pipewire::sys::pw_properties_set(p, key.as_ptr(), val.as_ptr());
        let key = CString::new("zestbay.plugin.instance_id").unwrap();
        let val = CString::new(instance_id_str).unwrap();
        pipewire::sys::pw_properties_set(p, key.as_ptr(), val.as_ptr());
        p
    }
}

unsafe fn add_ports(filter: *mut pipewire::sys::pw_filter, config: &FilterConfig) -> FilterPorts {
    let mut ports = FilterPorts {
        inputs: Vec::with_capacity(config.audio_inputs),
        outputs: Vec::with_capacity(config.audio_outputs),
        midi_in: std::ptr::null_mut(),
        midi_outs: Vec::new(),
    };

    unsafe {
        add_audio_inputs(filter, config.audio_inputs, &mut ports.inputs);
        add_audio_outputs(filter, config.audio_outputs, &mut ports.outputs);
    }

    if config.midi_ports {
        add_midi_ports(
            &mut ports,
            &config.display_name,
            &config.midi_outputs,
            |direction, name| unsafe { add_port(filter, direction, name, b"8 bit raw midi\0") },
        );
    }

    ports
}

unsafe fn add_audio_inputs(
    filter: *mut pipewire::sys::pw_filter,
    count: usize,
    inputs: &mut Vec<*mut std::ffi::c_void>,
) {
    for i in 0..count {
        let port_name = CString::new(format!("input_{}", i)).unwrap();
        let port_data = unsafe {
            add_port(
                filter,
                libspa::sys::SPA_DIRECTION_INPUT,
                &port_name,
                b"32 bit float mono audio\0",
            )
        };
        if port_data.is_null() {
            log::error!("Failed to add input port {}", i);
        } else {
            unsafe { (*(port_data as *mut PortData)).index = i as u32 };
        }
        inputs.push(port_data);
    }
}

unsafe fn add_audio_outputs(
    filter: *mut pipewire::sys::pw_filter,
    count: usize,
    outputs: &mut Vec<*mut std::ffi::c_void>,
) {
    for i in 0..count {
        let port_name = CString::new(format!("output_{}", i)).unwrap();
        let port_data = unsafe {
            add_port(
                filter,
                libspa::sys::SPA_DIRECTION_OUTPUT,
                &port_name,
                b"32 bit float mono audio\0",
            )
        };
        if port_data.is_null() {
            log::error!("Failed to add output port {}", i);
        } else {
            unsafe { (*(port_data as *mut PortData)).index = i as u32 };
        }
        outputs.push(port_data);
    }
}

#[inline]
fn c_str(bytes: &[u8]) -> *const std::os::raw::c_char {
    bytes.as_ptr() as *const std::os::raw::c_char
}

unsafe fn add_port(
    filter: *mut pipewire::sys::pw_filter,
    direction: libspa::sys::spa_direction,
    name: &CString,
    format: &[u8],
) -> *mut std::ffi::c_void {
    unsafe {
        let port_props = pipewire::sys::pw_properties_new(
            c_str(b"port.name\0"),
            name.as_ptr(),
            c_str(b"format.dsp\0"),
            c_str(format),
            std::ptr::null::<std::os::raw::c_char>(),
        );
        pipewire::sys::pw_filter_add_port(
            filter,
            direction,
            pipewire::sys::pw_filter_port_flags_PW_FILTER_PORT_FLAG_MAP_BUFFERS,
            std::mem::size_of::<PortData>(),
            port_props,
            std::ptr::null_mut(),
            0,
        )
    }
}

fn filter_events<P: FilterProcessor>() -> Box<pipewire::sys::pw_filter_events> {
    Box::new(pipewire::sys::pw_filter_events {
        version: pipewire::sys::PW_VERSION_FILTER_EVENTS,
        destroy: None,
        state_changed: Some(on_state_changed::<P>),
        io_changed: None,
        param_changed: None,
        add_buffer: None,
        remove_buffer: None,
        process: Some(on_process::<P>),
        drained: None,
        command: None,
    })
}

unsafe fn add_listener<P>(
    filter: *mut pipewire::sys::pw_filter,
    events: &pipewire::sys::pw_filter_events,
    user_data: *mut FilterData<P>,
) -> Box<libspa::sys::spa_hook> {
    let mut hook = Box::new(unsafe { std::mem::zeroed::<libspa::sys::spa_hook>() });
    unsafe {
        pipewire::sys::pw_filter_add_listener(
            filter,
            hook.as_mut() as *mut libspa::sys::spa_hook,
            events as *const pipewire::sys::pw_filter_events,
            user_data as *mut std::ffi::c_void,
        );
    }
    hook
}

unsafe fn connect_or_destroy<P>(
    filter: *mut pipewire::sys::pw_filter,
    user_data: *mut FilterData<P>,
    instance_id: PluginInstanceId,
) -> Result<(), Box<dyn std::error::Error>> {
    let flags = pipewire::sys::pw_filter_flags_PW_FILTER_FLAG_RT_PROCESS;
    let ret =
        unsafe { pipewire::sys::pw_filter_connect(filter, flags, std::ptr::null_mut(), 0) };
    if ret < 0 {
        unsafe {
            pipewire::sys::pw_filter_destroy(filter);
            drop(Box::from_raw(user_data));
        }
        global_cpu_tracker().unregister(instance_id);
        return Err(format!("Failed to connect pw_filter: error {}", ret).into());
    }
    Ok(())
}

fn log_created<P: FilterProcessor>(config: &FilterConfig) {
    log::info!(
        "{} filter node created: {} (instance {}, {} in / {} out)",
        P::FORMAT,
        config.display_name,
        config.instance_id,
        config.audio_inputs,
        config.audio_outputs,
    );
    if config.hold {
        log::warn!(
            "{} is held after crashing: audio passes straight through and the plugin is not run",
            config.display_name
        );
    }
}
