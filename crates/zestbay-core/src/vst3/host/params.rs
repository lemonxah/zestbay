use super::*;

pub(super) struct ScannedParams {
    pub(super) params: Vec<Vst3Param>,
    pub(super) initial_values: Vec<f64>,
    pub(super) bypass_param_id: Option<u32>,
}

pub(super) unsafe fn scan_parameters(
    controller: Option<&vst3::ComPtr<IEditController>>,
) -> ScannedParams {
    unsafe {
        let mut params = Vec::new();
        let mut initial_values = Vec::new();
        let mut bypass_param_id: Option<u32> = None;

        if let Some(ctrl) = controller {
            for idx in 0..ctrl.getParameterCount() {
                let mut pinfo: ParameterInfo = std::mem::zeroed();
                if ctrl.getParameterInfo(idx, &mut pinfo) != kResultOk {
                    continue;
                }
                let is_hidden = pinfo.flags & ParameterInfo_::ParameterFlags_::kIsHidden != 0;
                let is_readonly =
                    pinfo.flags & ParameterInfo_::ParameterFlags_::kIsReadOnly != 0;
                let is_bypass_param =
                    pinfo.flags & ParameterInfo_::ParameterFlags_::kIsBypass != 0;
                if is_bypass_param {
                    bypass_param_id = Some(pinfo.id);
                }
                if is_hidden || is_readonly || is_bypass_param {
                    continue;
                }
                initial_values.push(ctrl.getParamNormalized(pinfo.id));
                params.push(Vst3Param {
                    id: pinfo.id,
                    port_index: params.len(),
                    name: read_string128(&pinfo.title),
                    default: pinfo.defaultNormalizedValue,
                    is_bypass: false,
                    is_toggle: pinfo.stepCount == 1,
                    step_count: pinfo.stepCount.max(0) as u32,
                });
            }
        }

        ScannedParams {
            params,
            initial_values,
            bypass_param_id,
        }
    }
}

pub(super) fn control_port_updates(
    params: &[Vst3Param],
    initial_values: &[f64],
) -> SharedPortUpdates {
    Arc::new(PortUpdates {
        control_inputs: params
            .iter()
            .zip(initial_values)
            .map(|(p, &v)| PortSlot {
                port_index: p.port_index,
                value: AtomicF32::new(v as f32),
            })
            .collect(),
        control_outputs: Vec::new(),
        atom_outputs: Vec::new(),
        atom_inputs: Vec::new(),
    })
}

impl Vst3PluginInstance {
    pub fn set_parameter(&self, port_index: usize, value: f32) {
        if self.params.iter().any(|p| p.port_index == port_index)
            && let Some(slot) = self
                .port_updates
                .control_inputs
                .iter()
                .find(|s| s.port_index == port_index)
        {
            slot.value.store(value.clamp(0.0, 1.0));
        }
    }

    pub fn sync_controller(&self) {
        let Some(ctrl) = &self.controller else {
            return;
        };
        for (i, slot) in self.port_updates.control_inputs.iter().enumerate() {
            let bits = slot.value.load().to_bits();
            let known = &self.shared.controller_bits[i];
            if known.load(Ordering::Relaxed) != bits {
                known.store(bits, Ordering::Relaxed);
                unsafe {
                    ctrl.setParamNormalized(self.shared.ids[i], f32::from_bits(bits) as f64);
                }
            }
        }
    }

    pub(super) fn refresh_param_values(&self) {
        let Some(ctrl) = &self.controller else {
            return;
        };
        for (i, slot) in self.port_updates.control_inputs.iter().enumerate() {
            let v = unsafe { ctrl.getParamNormalized(self.shared.ids[i]) } as f32;
            self.shared.controller_bits[i].store(v.to_bits(), Ordering::Relaxed);
            slot.value.store(v);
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
                min: 0.0,
                max: 1.0,
                default: p.default as f32,
                is_toggle: p.is_toggle,
            })
            .collect()
    }
}
