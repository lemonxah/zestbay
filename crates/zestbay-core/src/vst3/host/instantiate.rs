use super::*;

static NEXT_INSTANCE_ID: AtomicU64 = AtomicU64::new(2_000_000);

fn next_instance_id() -> PluginInstanceId {
    NEXT_INSTANCE_ID.fetch_add(1, Ordering::Relaxed)
}

unsafe fn create_component(
    factory: &vst3::ComPtr<IPluginFactory>,
    plugin_id: &str,
) -> Option<(vst3::ComPtr<IComponent>, vst3::ComPtr<IAudioProcessor>, *mut HostApplication)> {
    unsafe {
        let cid = crate::vst3::scanner::hex_to_tuid(plugin_id)?;

        let mut obj: *mut std::ffi::c_void = std::ptr::null_mut();
        let result = factory.createInstance(
            cid.as_ptr() as FIDString,
            IComponent_iid.as_ptr() as FIDString,
            &mut obj,
        );
        if result != kResultOk || obj.is_null() {
            log::error!("VST3: createInstance failed for {}", plugin_id);
            return None;
        }

        let component = vst3::ComPtr::<IComponent>::from_raw(obj as *mut IComponent)?;

        let host_app = new_host_application(std::ptr::null_mut());

        if component.initialize(host_app as *mut FUnknown) != kResultOk {
            log::error!("VST3: initialize failed for {}", plugin_id);
            drop(component);
            crate::vst3::com_host::release_host_application(host_app);
            return None;
        }

        let processor = match component.cast::<IAudioProcessor>() {
            Some(p) => p,
            None => {
                log::error!("VST3: no IAudioProcessor for {}", plugin_id);
                component.terminate();
                drop(component);
                crate::vst3::com_host::release_host_application(host_app);
                return None;
            }
        };
        Some((component, processor, host_app))
    }
}

unsafe fn create_controller(
    factory: &vst3::ComPtr<IPluginFactory>,
    component: &vst3::ComPtr<IComponent>,
    host_app: *mut HostApplication,
    plugin_info: &PluginInfo,
) -> (Option<vst3::ComPtr<IEditController>>, bool) {
    unsafe {
        let mut controller_cid: TUID = std::mem::zeroed();
        let has_separate_controller =
            component.getControllerClassId(&mut controller_cid) == kResultOk;

        let mut single_component = false;
        let controller: Option<vst3::ComPtr<IEditController>> =
            if let Some(ec) = component.cast::<IEditController>() {
                log::info!("VST3: {} — controller is same object as component", plugin_info.name);
                single_component = true;
                Some(ec)
            } else if has_separate_controller {
                let mut ctrl_obj: *mut std::ffi::c_void = std::ptr::null_mut();
                let r = factory.createInstance(
                    controller_cid.as_ptr() as FIDString,
                    IEditController_iid.as_ptr() as FIDString,
                    &mut ctrl_obj,
                );
                if r == kResultOk && !ctrl_obj.is_null() {
                    vst3::ComPtr::<IEditController>::from_raw(ctrl_obj as *mut IEditController)
                        .and_then(|ec| {
                            let init_r = ec.initialize(host_app as *mut FUnknown);
                            log::info!(
                                "VST3: {} — separate controller initialized (result={})",
                                plugin_info.name,
                                init_r,
                            );
                            (init_r == kResultOk).then_some(ec)
                        })
                } else {
                    None
                }
            } else {
                None
            };
        (controller, single_component)
    }
}

unsafe fn connect_controller(
    component: &vst3::ComPtr<IComponent>,
    controller: Option<&vst3::ComPtr<IEditController>>,
    single_component: bool,
    plugin_info: &PluginInfo,
) -> Option<(vst3::ComPtr<IConnectionPoint>, vst3::ComPtr<IConnectionPoint>)> {
    unsafe {
        let mut connection = None;
        if let (Some(ctrl), false) = (controller, single_component)
            && let (Some(comp_cp), Some(ctrl_cp)) =
                (component.cast::<IConnectionPoint>(), ctrl.cast::<IConnectionPoint>())
        {
            comp_cp.connect(ctrl_cp.as_ptr());
            ctrl_cp.connect(comp_cp.as_ptr());
            log::info!(
                "VST3: {} — connected component ↔ controller via IConnectionPoint",
                plugin_info.name
            );
            connection = Some((comp_cp, ctrl_cp));
        }
        connection
    }
}

unsafe fn install_component_handler(
    controller: Option<&vst3::ComPtr<IEditController>>,
    instance_id: PluginInstanceId,
    shared: &Arc<Vst3SharedParams>,
    plugin_id: &str,
) -> *mut HostComponentHandler {
    unsafe {
        let component_handler = new_host_component_handler(instance_id, shared.clone());
        if let Some(ctrl) = controller {
            let ch_ptr = component_handler as *mut IComponentHandler;
            let result = ((*(*ctrl.as_ptr()).vtbl).setComponentHandler)(ctrl.as_ptr(), ch_ptr);
            if result != kResultOk {
                log::warn!("VST3: setComponentHandler returned {} for {}", result, plugin_id);
            }
        }
        component_handler
    }
}

unsafe fn initial_rt_state(
    buses: &BusLayout,
    controller: Option<&vst3::ComPtr<IEditController>>,
    ids: &[ParamID],
    initial_values: &[f64],
    plugin_id: &str,
) -> RtState {
    unsafe {
        let last_applied: Vec<f64> = initial_values.iter().map(|&v| v as f32 as f64).collect();
        let mut rt = RtState::new(&buses.input_bus_channels, &buses.output_bus_channels, ids, last_applied);
        if buses.has_midi_in && let Some(ctrl) = controller {
            rt.midi_map = MidiMap::query(ctrl, ids);
            if let Some(map) = &rt.midi_map {
                log::debug!(
                    "VST3: {} maps MIDI controllers to {} parameters",
                    plugin_id,
                    map.targets.len()
                );
            }
        }
        rt
    }
}

impl Vst3PluginInstance {
    /// # Safety
    /// Loads and runs foreign plugin code. Call only from the main thread, and only with a path to a plugin library that is safe to load into this process.
    pub unsafe fn new(
        bundle_path: &str,
        plugin_id: &str,
        plugin_info: &PluginInfo,
        sample_rate: f64,
        state: Option<&[u8]>,
    ) -> Option<Self> {
        unsafe {
            threading::set_main_thread();
            let instance_id = next_instance_id();

            let so_path = crate::vst3::scanner::find_bundle_binary(std::path::Path::new(bundle_path))?;
            let so_str = so_path.to_str()?;
            let library = Vst3Library::open(so_str)?;
            let factory = library.plugin_factory(so_str)?;
            let (component, processor, host_app) = create_component(&factory, plugin_id)?;
            let (controller, single_component) = create_controller(&factory, &component, host_app, plugin_info);
            let connection = connect_controller(&component, controller.as_ref(), single_component, plugin_info);
            apply_initial_state(&component, controller.as_ref(), state, plugin_info);
            let buses = activate_buses(&component, plugin_info);
            let ScannedParams { params, initial_values, bypass_param_id } = scan_parameters(controller.as_ref());

            let port_updates = control_port_updates(&params, &initial_values);
            let ids: Vec<ParamID> = params.iter().map(|p| p.id).collect();
            let shared = Arc::new(Vst3SharedParams::new(port_updates.clone(), ids.clone()));
            let component_handler = install_component_handler(controller.as_ref(), instance_id, &shared, plugin_id);
            let rt = initial_rt_state(&buses, controller.as_ref(), &ids, &initial_values, plugin_id);

            let inst = Self {
                component,
                processor,
                controller,
                single_component,
                connection,
                plugin_id: plugin_id.to_string(),
                display_name: plugin_info.name.clone(),
                audio_input_channels: buses.audio_input_channels,
                audio_output_channels: buses.audio_output_channels,
                has_midi_in: buses.has_midi_in,
                midi_output_names: buses.midi_output_names,
                input_bus_channels: buses.input_bus_channels,
                output_bus_channels: buses.output_bus_channels,
                params,
                bypass_param_id,
                port_updates,
                shared,
                bypassed: AtomicBool::new(false),
                sample_rate,
                active: AtomicBool::new(false),
                processing: Cell::new(false),
                needs_restart: Cell::new(false),
                parked: Cell::new(false),
                latency: Cell::new(None),
                gate: RtGate::new(),
                rt: RtZone::new(rt),
                host_app,
                component_handler,
                _library: library,
            };

            if !inst.activate() {
                return None;
            }
            Some(inst)
        }
    }
}
