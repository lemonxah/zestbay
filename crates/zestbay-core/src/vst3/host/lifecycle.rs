use super::*;

impl Vst3PluginInstance {
    pub(super) unsafe fn activate(&self) -> bool {
        unsafe {
            let mut setup = ProcessSetup {
                processMode: ProcessModes_::kRealtime as i32,
                symbolicSampleSize: SymbolicSampleSizes_::kSample32 as i32,
                maxSamplesPerBlock: MAX_BLOCK as i32,
                sampleRate: self.sample_rate,
            };
            if self.processor.setupProcessing(&mut setup) != kResultOk {
                log::error!("VST3: setupProcessing failed for {}", self.plugin_id);
                return false;
            }
            if self.component.setActive(1) != kResultOk {
                log::error!("VST3: setActive failed for {}", self.plugin_id);
                return false;
            }
            self.active.store(true, Ordering::Release);
            self.processing
                .set(self.processor.setProcessing(1) == kResultOk);
            if !self.processing.get() {
                log::warn!(
                    "VST3: setProcessing returned error for {} (continuing anyway)",
                    self.plugin_id
                );
            }
            true
        }
    }

    unsafe fn deactivate(&self) {
        unsafe {
            if self.processing.get() {
                self.processor.setProcessing(0);
                self.processing.set(false);
            }
            if self.active.load(Ordering::Acquire) {
                self.component.setActive(0);
                self.active.store(false, Ordering::Release);
            }
        }
    }

    pub fn idle(&self) {
        use vst3::Steinberg::Vst::RestartFlags_::*;

        self.sync_controller();
        let flags = self.shared.restart_flags.swap(0, Ordering::AcqRel);
        if flags == 0 {
            return;
        }
        if flags & kParamValuesChanged != 0 {
            self.refresh_param_values();
        }
        if flags & kLatencyChanged != 0 {
            self.latency.set(None);
            log::info!("VST3: {} latency changed to {} samples", self.display_name, self.latency());
        }
        if flags & (kIoChanged | kReloadComponent) != 0 {
            log::info!("VST3: {} requested a component restart (0x{:x})", self.display_name, flags);
            self.needs_restart.set(true);
        }
        if flags & kMidiCCAssignmentChanged != 0 {
            self.reload_midi_map();
        }
    }

    pub fn needs_restart(&self) -> bool {
        self.needs_restart.get()
    }

    pub fn restart(&self) -> bool {
        if self.parked.get() {
            return false;
        }
        if !self.gate.suspend(Duration::from_secs(1)) {
            return true;
        }
        self.needs_restart.set(false);
        self.latency.set(None);
        let ok = unsafe {
            self.deactivate();
            let same_layout = bus_channels(&self.component, K_INPUT) == self.input_bus_channels
                && bus_channels(&self.component, K_OUTPUT) == self.output_bus_channels;
            if !same_layout {
                log::info!("VST3: {} changed its audio bus layout", self.display_name);
            }
            same_layout && self.activate()
        };
        if ok {
            self.gate.resume();
        } else {
            self.parked.set(true);
        }
        log::info!("VST3: {} restarted (ok={})", self.display_name, ok);
        ok
    }

    pub fn reset_state(&self) {
        if self.parked.get() || !self.processing.get() {
            return;
        }
        unsafe {
            self.processor.setProcessing(0);
            self.processor.setProcessing(1);
        }
    }

    pub fn is_parked(&self) -> bool {
        self.parked.get()
    }
}

impl Drop for Vst3PluginInstance {
    fn drop(&mut self) {
        crate::vst3::ui::force_close_for_controller(self.controller_ptr());
        self.gate.suspend(Duration::from_secs(2));
        unsafe {
            self.deactivate();

            if let Some((comp_cp, ctrl_cp)) = self.connection.take() {
                comp_cp.disconnect(ctrl_cp.as_ptr());
                ctrl_cp.disconnect(comp_cp.as_ptr());
            }

            if let Some(controller) = &self.controller {
                ((*(*controller.as_ptr()).vtbl).setComponentHandler)(
                    controller.as_ptr(),
                    std::ptr::null_mut(),
                );
                if !self.single_component {
                    controller.terminate();
                }
            }
            self.controller = None;

            self.component.terminate();

            crate::vst3::com_host::release_host_component_handler(self.component_handler);
            crate::vst3::com_host::release_host_application(self.host_app);
        }
    }
}
