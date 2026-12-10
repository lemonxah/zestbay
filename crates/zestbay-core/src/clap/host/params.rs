use super::*;

pub(super) struct ParamSetup {
    pub(super) params_ext: *const clap_plugin_params,
    pub(super) params: Vec<ClapParam>,
    pub(super) id_index: Vec<(clap_id, usize)>,
    pub(super) cookies: Vec<AtomicPtr<c_void>>,
    pub(super) port_updates: SharedPortUpdates,
    pub(super) last_applied: Vec<f64>,
}

pub(super) unsafe fn setup_params(plugin_ptr: *const clap_plugin) -> ParamSetup {
    let (params_ext, params, cookies, initial_values) = unsafe { scan_params(plugin_ptr) };

    let mut id_index: Vec<(clap_id, usize)> =
        params.iter().enumerate().map(|(i, p)| (p.id, i)).collect();
    id_index.sort_unstable_by_key(|&(id, _)| id);

    let port_updates = Arc::new(PortUpdates {
        control_inputs: params
            .iter()
            .zip(&initial_values)
            .map(|(p, &v)| PortSlot {
                port_index: p.port_index,
                value: AtomicF32::new(v as f32),
            })
            .collect(),
        control_outputs: Vec::new(),
        atom_outputs: Vec::new(),
        atom_inputs: Vec::new(),
    });
    let last_applied: Vec<f64> = initial_values.iter().map(|&v| v as f32 as f64).collect();

    ParamSetup {
        params_ext,
        params,
        id_index,
        cookies,
        port_updates,
        last_applied,
    }
}

unsafe fn scan_params(
    plugin_ptr: *const clap_plugin,
) -> (*const clap_plugin_params, Vec<ClapParam>, Vec<AtomicPtr<c_void>>, Vec<f64>) {
    unsafe {
        let mut params = Vec::new();
        let mut cookies = Vec::new();
        let mut initial_values = Vec::new();
        let params_ext = get_plugin_ext::<clap_plugin_params>(
            plugin_ptr,
            clap_sys::ext::params::CLAP_EXT_PARAMS,
        );
        if !params_ext.is_null() {
            let pe = &*params_ext;
            if let (Some(count_fn), Some(get_info)) = (pe.count, pe.get_info) {
                let n = count_fn(plugin_ptr);
                for idx in 0..n {
                    let mut info: clap_sys::ext::params::clap_param_info = std::mem::zeroed();
                    if !get_info(plugin_ptr, idx, &mut info) {
                        continue;
                    }
                    let is_hidden =
                        info.flags & clap_sys::ext::params::CLAP_PARAM_IS_HIDDEN != 0;
                    let is_readonly =
                        info.flags & clap_sys::ext::params::CLAP_PARAM_IS_READONLY != 0;
                    if is_hidden || is_readonly {
                        continue;
                    }
                    let mut value = info.default_value;
                    if let Some(get_val) = pe.get_value {
                        get_val(plugin_ptr, info.id, &mut value);
                    }
                    let is_stepped =
                        info.flags & clap_sys::ext::params::CLAP_PARAM_IS_STEPPED != 0;
                    let is_toggle =
                        is_stepped && info.min_value == 0.0 && info.max_value == 1.0;
                    let step_count = if is_stepped && info.max_value > info.min_value {
                        (info.max_value - info.min_value).round() as u32
                    } else {
                        0
                    };
                    params.push(ClapParam {
                        id: info.id,
                        port_index: params.len(),
                        name: read_clap_name(&info.name),
                        min: info.min_value,
                        max: info.max_value,
                        default: info.default_value,
                        is_toggle,
                        step_count,
                    });
                    cookies.push(AtomicPtr::new(info.cookie));
                    initial_values.push(value);
                }
            }
        }
        (params_ext, params, cookies, initial_values)
    }
}

fn read_clap_name(name: &[std::ffi::c_char]) -> String {
    let bytes: Vec<u8> = name.iter().take_while(|&&c| c != 0).map(|&c| c as u8).collect();
    String::from_utf8(bytes).unwrap_or_else(|_| "?".to_string())
}

impl ClapPluginInstance {
    pub fn set_parameter(&self, port_index: usize, value: f32) {
        if let Some(p) = self.params.iter().find(|p| p.port_index == port_index) {
            let clamped = crate::plugin::clamp_to_range(value as f64, p.min, p.max);
            if let Some(slot) = self
                .port_updates
                .control_inputs
                .iter()
                .find(|s| s.port_index == port_index)
            {
                slot.value.store(clamped as f32);
                self.host_param_dirty.store(true, Ordering::Release);
            }
        }
    }

    pub(super) fn refresh_param_values(&self) {
        if self.params_ext.is_null() {
            return;
        }
        unsafe {
            let Some(get_value) = (*self.params_ext).get_value else {
                return;
            };
            for (p, slot) in self.params.iter().zip(&self.port_updates.control_inputs) {
                let mut v = 0.0;
                if get_value(self.plugin, p.id, &mut v) {
                    slot.value.store(v as f32);
                }
            }
        }
    }

    pub(super) fn refresh_cookies(&self) {
        if self.params_ext.is_null() {
            return;
        }
        unsafe {
            let pe = &*self.params_ext;
            let (Some(count), Some(get_info)) = (pe.count, pe.get_info) else {
                return;
            };
            for index in 0..count(self.plugin) {
                let mut info: clap_sys::ext::params::clap_param_info = std::mem::zeroed();
                if get_info(self.plugin, index, &mut info)
                    && let Ok(pos) = self.id_index.binary_search_by_key(&info.id, |&(id, _)| id)
                {
                    self.cookies[self.id_index[pos].1].store(info.cookie, Ordering::Release);
                }
            }
        }
    }

    pub fn get_parameters(&self) -> Vec<ParameterValue> {
        self.params
            .iter()
            .zip(&self.port_updates.control_inputs)
            .map(|(p, slot)| ParameterValue {
                port_index: p.port_index,
                symbol: format!("param_{}", p.id),
                name: p.name.clone(),
                value: slot.value.load(),
                min: p.min as f32,
                max: p.max as f32,
                default: p.default as f32,
                is_toggle: p.is_toggle,
            })
            .collect()
    }

    pub(super) fn flush_params(&self) {
        if !self.activated.get() || self.params_ext.is_null() {
            return;
        }
        let Some(flush) = (unsafe { (*self.params_ext).flush }) else {
            return;
        };
        if !self.gate.suspend(Duration::from_millis(5)) {
            self.host_param_dirty.store(true, Ordering::Release);
            return;
        }
        let rt = unsafe { &mut *self.rt.get() };
        let Self {
            params,
            id_index,
            cookies,
            port_updates,
            plugin,
            ..
        } = self;
        collect_param_events(params, cookies, &port_updates.control_inputs, rt);
        rt.midi_events.clear();
        let in_data = InputEvents {
            params: &rt.param_events,
            midi: &rt.midi_events,
        };
        let in_events = in_data.as_clap();
        let out_ctx = OutputEvents {
            id_index,
            slots: &port_updates.control_inputs,
            last_applied: rt.last_applied.as_mut_ptr(),
            midi: std::ptr::null_mut(),
        };
        let out_events = out_ctx.as_clap();
        threading::with_audio_thread(|| unsafe { flush(*plugin, &in_events, &out_events) });
        self.gate.resume();
    }
}
