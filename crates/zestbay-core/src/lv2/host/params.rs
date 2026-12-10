use super::*;

impl Lv2PluginInstance {
    fn control_input_slot(&self, idx: usize) -> Option<&PortSlot> {
        self.port_updates.control_inputs.get(idx)
    }

    pub fn set_parameter(&self, port_index: usize, value: f32) {
        if value.is_nan() {
            return;
        }
        if let Some(idx) = self
            .control_inputs
            .iter()
            .position(|cp| cp.index == port_index)
        {
            let cp = &self.control_inputs[idx];
            let clamped =
                crate::plugin::clamp_to_range(value as f64, cp.min as f64, cp.max as f64) as f32;
            if let Some(slot) = self.control_input_slot(idx) {
                slot.value.store(clamped);
            }
        }
    }

    pub fn set_bypassed(&self, bypassed: bool) {
        self.bypassed.store(bypassed, Ordering::Relaxed);
    }

    pub fn is_bypassed(&self) -> bool {
        self.bypassed.load(Ordering::Relaxed)
    }

    pub fn get_parameters(&self) -> Vec<Lv2ParameterValue> {
        self.control_inputs
            .iter()
            .enumerate()
            .map(|(i, cp)| Lv2ParameterValue {
                port_index: cp.index,
                symbol: cp.symbol.clone(),
                name: cp.name.clone(),
                value: self
                    .control_input_slot(i)
                    .map_or(cp.value, |s| s.value.load()),
                min: cp.min,
                max: cp.max,
                default: cp.default,
                is_toggle: cp.is_toggle,
            })
            .collect()
    }
}
