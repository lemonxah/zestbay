use super::*;

impl Host {
    pub(crate) fn set_plugin_bypass(&self, instance_id: u64, bypassed: bool) {
        if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
            inst.set_bypassed(bypassed);
        } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
            inst.set_bypassed(bypassed);
        } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
            inst.set_bypassed(bypassed);
        } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
            inst.set_bypassed(bypassed);
        } else if let Some(inst) = self.ladspa_instances.borrow().get(&instance_id) {
            inst.set_bypassed(bypassed);
        } else {
            self.patch_queued_add(instance_id, |req| req.bypassed = bypassed);
        }
    }

    pub(crate) fn set_plugin_enabled(&self, instance_id: u64, enabled: bool) {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.set_enabled(enabled);
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.set_enabled(enabled);
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.set_enabled(enabled);
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.set_enabled(enabled);
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.set_enabled(enabled);
        } else {
            self.patch_queued_add(instance_id, |req| req.enabled = enabled);
        }
    }

    pub(crate) fn set_plugin_hold(&self, instance_id: u64, hold: bool) {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.set_hold(hold);
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.set_hold(hold);
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.set_hold(hold);
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.set_hold(hold);
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.set_hold(hold);
        } else {
            self.patch_queued_add(instance_id, |req| req.hold = hold);
        }
    }

    pub(crate) fn rename_plugin(&self, instance_id: u64, display_name: String) {
        let live = match self.meta.borrow_mut().get_mut(&instance_id) {
            Some(meta) => {
                meta.display_name = display_name.clone();
                true
            }
            None => false,
        };
        if !live {
            self.patch_queued_add(instance_id, |req| req.display_name = display_name);
        }
    }

    pub(crate) fn plugin_held(&self, instance_id: u64) -> bool {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.is_held()
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.is_held()
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.is_held()
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.is_held()
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.is_held()
        } else {
            false
        }
    }

    pub(crate) fn plugin_enabled(&self, instance_id: u64) -> bool {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else {
            true
        }
    }
}
