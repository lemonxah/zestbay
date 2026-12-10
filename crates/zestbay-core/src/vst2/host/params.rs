use super::*;

impl Vst2PluginInstance {
    pub fn set_parameter(&self, port_index: usize, value: f32) {
        if value.is_finite()
            && let Some(slot) = self.port_updates.control_inputs.get(port_index)
        {
            slot.value.store(value.clamp(0.0, 1.0));
            self.params_dirty.store(true, Ordering::Release);
        }
    }

    pub fn get_parameters(&self) -> Vec<ParameterValue> {
        self.params
            .iter()
            .zip(&self.port_updates.control_inputs)
            .map(|(p, slot)| ParameterValue {
                port_index: p.port_index,
                symbol: format!("param_{}", p.port_index),
                name: p.name.clone(),
                value: slot.value.load(),
                min: 0.0,
                max: 1.0,
                default: p.default,
                is_toggle: p.is_toggle,
            })
            .collect()
    }

    #[inline]
    pub(super) fn apply_parameters(&self) {
        let applied = self
            .loaded
            .host
            .applied
            .get()
            .expect("initialized before activation");
        for (i, slot) in self.port_updates.control_inputs.iter().enumerate() {
            let value = slot.value.load();
            if value.is_finite() && value != applied[i].load() {
                applied[i].store(value);
                unsafe {
                    if let Some(set) = (*self.loaded.raw).set_parameter {
                        set(self.loaded.raw, i as i32, value.clamp(0.0, 1.0));
                    }
                }
            }
        }
    }

    fn audio_running(&self) -> bool {
        let position = self.loaded.host.position.load(Ordering::Relaxed);
        if position != self.seen_position.get() {
            self.seen_position.set(position);
            self.position_moved.set(Instant::now());
        }
        self.position_moved.get().elapsed() < RT_IDLE_BEFORE_FLUSH
    }

    fn publish_plugin_values(&self) {
        let Some(applied) = self.loaded.host.applied.get() else {
            return;
        };
        for (i, slot) in self.port_updates.control_inputs.iter().enumerate() {
            let current = slot.value.load();
            if current.to_bits() != applied[i].load().to_bits() {
                continue;
            }
            let value = self.loaded.parameter(i as i32);
            if value.is_finite() && value != current {
                slot.value.replace_if(current, value);
            }
        }
    }

    pub fn idle(&self) {
        if self.parked.get() || self.needs_restart() {
            return;
        }
        let audio_running = self.audio_running();
        if !self.params_dirty.load(Ordering::Acquire)
            && !self.loaded.host.refresh.load(Ordering::Acquire)
        {
            return;
        }
        if audio_running {
            if self.loaded.host.refresh.swap(false, Ordering::AcqRel) {
                self.publish_plugin_values();
            }
            return;
        }
        if !self.gate.suspend(Duration::from_millis(2)) {
            return;
        }
        self.params_dirty.store(false, Ordering::Release);
        self.apply_parameters();
        if self.loaded.host.refresh.swap(false, Ordering::AcqRel) {
            for (i, slot) in self.port_updates.control_inputs.iter().enumerate() {
                let value = self.loaded.parameter(i as i32);
                slot.value.store(value);
                self.loaded.host.applied.get().unwrap()[i].store(value);
            }
        }
        self.gate.resume();
    }
}
