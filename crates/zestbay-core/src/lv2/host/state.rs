use super::*;

impl Lv2PluginInstance {
    pub fn set_state_scope(&mut self, stable_id: &str) {
        if stable_id.is_empty() {
            return;
        }
        self.state_path_setup.set_scope(stable_id);
    }

    pub fn has_state_interface(&self) -> bool {
        self.state_iface.is_some()
    }

    /// # Safety
    /// Call only from the main thread while the plugin instance is alive and its state is not being restored on another thread.
    pub unsafe fn save_state(&self) -> Option<Vec<StateEntry>> {
        let iface = self.state_iface?;
        unsafe {
            crate::lv2::state::save_plugin_state(
                self.lv2_handle,
                iface.as_ptr(),
                &self.urid_mapper,
                &self.state_path_setup,
            )
        }
    }

    /// # Safety
    /// Call only from the main thread while the plugin instance is alive and its state is not being saved on another thread.
    pub unsafe fn restore_state(&self, entries: &[StateEntry]) {
        let Some(iface) = self.state_iface else {
            return;
        };
        unsafe {
            crate::lv2::state::restore_plugin_state(
                self.lv2_handle,
                iface.as_ptr(),
                &self.urid_mapper,
                entries,
                &self.state_path_setup,
            );
        }
    }
}
