use super::*;

impl ClapPluginInstance {
    pub fn idle(&self) {
        unsafe {
            let plugin_ref = &*self.plugin;
            if self.host_data.callback_requested.swap(false, Ordering::AcqRel)
                && let Some(on_main) = plugin_ref.on_main_thread
            {
                on_main(self.plugin);
            }
        }

        let rescan = self.host_data.rescan_flags.swap(0, Ordering::AcqRel);
        if rescan & (CLAP_PARAM_RESCAN_VALUES | CLAP_PARAM_RESCAN_ALL) != 0 {
            self.refresh_param_values();
        }
        if rescan & (CLAP_PARAM_RESCAN_INFO | CLAP_PARAM_RESCAN_ALL) != 0 {
            self.refresh_cookies();
            log::warn!(
                "CLAP: {} changed its parameter list; reload the plugin to pick it up",
                self.display_name
            );
        }

        let count = self.process_count.load(Ordering::Relaxed);
        if count != self.last_seen_process_count.get() {
            self.last_seen_process_count.set(count);
            self.last_process_change.set(Instant::now());
            return;
        }
        if self.last_process_change.get().elapsed() < RT_IDLE_BEFORE_FLUSH {
            return;
        }
        let flush = self.host_data.flush_requested.swap(false, Ordering::AcqRel);
        let dirty = self.host_param_dirty.swap(false, Ordering::AcqRel);
        if flush || dirty {
            self.flush_params();
        }
    }

    pub fn needs_restart(&self) -> bool {
        self.host_data.restart_requested.load(Ordering::Acquire)
    }

    pub fn restart(&self) -> bool {
        if self.parked.get() {
            return false;
        }
        if !self.host_data.restart_requested.swap(false, Ordering::AcqRel) && self.activated.get()
        {
            return true;
        }
        if !self.gate.suspend(Duration::from_secs(1)) {
            self.host_data.restart_requested.store(true, Ordering::Release);
            return true;
        }
        self.latency.set(None);
        unsafe {
            self.stop_and_deactivate();
            let (ins, outs) = query_audio_ports(self.plugin);
            if ins != self.input_port_channels || outs != self.output_port_channels {
                log::info!("CLAP: {} changed its audio port layout", self.display_name);
                self.parked.set(true);
                return false;
            }
            let plugin_ref = &*self.plugin;
            self.activated.set(match plugin_ref.activate {
                Some(activate) => activate(self.plugin, self.sample_rate, 1, MAX_BLOCK as u32),
                None => true,
            });
            if !self.activated.get() {
                log::error!("CLAP: re-activate failed for {}", self.display_name);
                self.parked.set(true);
                return false;
            }
            self.gate.resume();
            log::info!("CLAP: {} restarted", self.display_name);
            true
        }
    }

    pub fn reset_state(&self) {
        if self.parked.get() || !self.activated.get() {
            return;
        }
        let plugin = self.plugin;
        if let Some(reset) = unsafe { (*plugin).reset } {
            threading::with_audio_thread(|| unsafe { reset(plugin) });
        }
    }

    pub fn is_parked(&self) -> bool {
        self.parked.get()
    }

    unsafe fn stop_and_deactivate(&self) {
        unsafe {
            let plugin_ref = &*self.plugin;
            let rt = &mut *self.rt.get();
            if rt.started {
                if let Some(stop) = plugin_ref.stop_processing {
                    threading::with_audio_thread(|| stop(self.plugin));
                }
                rt.started = false;
            }
            if self.activated.get() {
                if let Some(deactivate) = plugin_ref.deactivate {
                    deactivate(self.plugin);
                }
                self.activated.set(false);
            }
        }
    }
}

impl Drop for ClapPluginInstance {
    fn drop(&mut self) {
        crate::clap::ui::force_close_for_plugin(self.plugin);
        crate::clap::ui::remove_plugin_callbacks(self.plugin);
        self.gate.suspend(Duration::from_secs(2));
        unsafe {
            self.stop_and_deactivate();
            let plugin_ref = &*self.plugin;
            if let Some(destroy) = plugin_ref.destroy {
                destroy(self.plugin);
            }
        }
        crate::clap::ui::remove_plugin_callbacks(self.plugin);
    }
}
