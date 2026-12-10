use super::*;

impl Host {
    pub(super) fn set_learn_mode_all(&self, enabled: bool) {
        for filter in self.lv2_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.clap_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.vst3_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.vst2_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.ladspa_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
    }

    pub(super) fn start_midi_learn(&self, instance_id: u64, port_index: usize) {
        self.set_learn_mode_all(false);
        if let Some(filter) = self.lv2_filters.borrow().get(&instance_id) {
            filter.set_learn_mode(true);
        } else if let Some(filter) = self.clap_filters.borrow().get(&instance_id) {
            filter.set_learn_mode(true);
        } else if let Some(filter) = self.vst3_filters.borrow().get(&instance_id) {
            filter.set_learn_mode(true);
        } else if let Some(filter) = self.vst2_filters.borrow().get(&instance_id) {
            filter.set_learn_mode(true);
        } else if let Some(filter) = self.ladspa_filters.borrow().get(&instance_id) {
            filter.set_learn_mode(true);
        }
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::MidiLearnStarted {
                instance_id,
                port_index,
            }));
    }

    pub(super) fn cancel_midi_learn(&self) {
        self.set_learn_mode_all(false);
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::MidiLearnCancelled));
    }

    pub(super) fn add_midi_mapping(&self, mapping: crate::midi::MidiCcMapping) {
        let existing = self
            .midi_mapping_table
            .borrow()
            .get(&mapping.source)
            .cloned();
        if let Some(existing_mapping) = existing {
            if existing_mapping.target == mapping.target {
                return;
            }
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingConflict {
                    source: mapping.source.clone(),
                    existing_label: existing_mapping.label.clone(),
                }));
            return;
        }

        let old_source = self
            .midi_mapping_table
            .borrow()
            .find_by_target(&mapping.target)
            .map(|m| m.source.clone());
        if let Some(old_source) = old_source {
            self.midi_mapping_table.borrow_mut().remove(&old_source);
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingRemoved(old_source)));
        }

        self.midi_mapping_table.borrow_mut().insert(mapping.clone());
        self.rebuild_resolved_mappings();
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::MidiMappingAdded(mapping)));
    }

    pub(super) fn remove_midi_mapping(&self, source: crate::midi::MidiCcSource) {
        let removed = self.midi_mapping_table.borrow_mut().remove(&source);
        if removed.is_some() {
            self.rebuild_resolved_mappings();
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingRemoved(source)));
        }
    }

    pub(super) fn remove_midi_mappings_where(
        &self,
        pred: impl Fn(&crate::midi::MidiCcMapping) -> bool,
    ) -> usize {
        let removed: Vec<crate::midi::MidiCcSource> = self
            .midi_mapping_table
            .borrow()
            .all_mappings()
            .into_iter()
            .filter(|m| pred(m))
            .map(|m| m.source.clone())
            .collect();
        if removed.is_empty() {
            return 0;
        }
        {
            let mut table = self.midi_mapping_table.borrow_mut();
            for source in &removed {
                table.remove(source);
            }
        }
        self.rebuild_resolved_mappings();
        let n = removed.len();
        for source in removed {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingRemoved(source)));
        }
        n
    }

    pub(super) fn remove_midi_mappings_for_device(&self, device_name: String) {
        let n = self.remove_midi_mappings_where(|m| m.source.device_name == device_name);
        log::info!("Removed {} MIDI mapping(s) for device '{}'", n, device_name);
    }

    pub(super) fn replace_midi_mappings(&self, mappings: Vec<crate::midi::MidiCcMapping>) {
        let mut table = crate::midi::MidiMappingTable::default();
        for mapping in mappings {
            table.insert(mapping);
        }
        *self.midi_mapping_table.borrow_mut() = table;
        self.rebuild_resolved_mappings();
    }

    pub(super) fn rebuild_resolved_mappings(&self) {
        let table = self.midi_mapping_table.borrow();

        let mut per_instance: HashMap<u64, Vec<crate::midi::filter::ResolvedMappingEntry>> =
            HashMap::new();

        for mapping in table.all_mappings() {
            let instance_id = mapping.target.instance_id;
            if let Some(entry) = self.resolve_mapping_entry(mapping) {
                per_instance.entry(instance_id).or_default().push(entry);
            }
        }

        let mut resolved_for = |id: &u64| {
            Arc::new(crate::midi::filter::ResolvedMappings::new(
                per_instance.remove(id).unwrap_or_default(),
            ))
        };
        for (id, filter) in self.lv2_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.clap_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.vst3_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.vst2_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.ladspa_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        drop(table);
        let ids: Vec<u64> = self.remote.borrow().keys().copied().collect();
        for id in ids {
            let mappings = self.remote_mappings(id);
            self.send_remote(id, &PwCommand::ReplaceMidiMappings(mappings));
        }
    }

    pub(super) fn resolve_mapping_entry(
        &self,
        mapping: &crate::midi::MidiCcMapping,
    ) -> Option<crate::midi::filter::ResolvedMappingEntry> {
        let instance_id = mapping.target.instance_id;

        if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
            return lv2_mapping_entry(inst, mapping);
        }

        if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
            return clap_mapping_entry(inst, mapping);
        }

        if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
            return vst3_mapping_entry(inst, mapping);
        }
        if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
            return vst2_mapping_entry(inst, mapping);
        }

        if let Some(inst) = self.ladspa_instances.borrow().get(&instance_id) {
            return ladspa_mapping_entry(inst, mapping);
        }

        log::debug!(
            "MIDI mapping target instance {} not loaded yet",
            instance_id
        );
        None
    }
}

fn lv2_mapping_entry(
    inst: &crate::lv2::host::Lv2PluginInstance,
    mapping: &crate::midi::MidiCcMapping,
) -> Option<crate::midi::filter::ResolvedMappingEntry> {
    let instance_id = mapping.target.instance_id;
    let port_index = mapping.target.port_index;
    let cp = inst
        .control_inputs
        .iter()
        .find(|cp| cp.index == port_index)?;
    Some(crate::midi::filter::ResolvedMappingEntry {
        port_updates: inst.port_updates.clone(),
        port_index,
        instance_id,
        min: cp.min,
        max: cp.max,
        mode: mapping.mode,
        source: mapping.source.clone(),
        is_logarithmic: cp.is_logarithmic && cp.min > 0.0 && cp.max > cp.min,
        is_toggle: cp.is_toggle,
        step_count: cp.step_count,
    })
}

fn clap_mapping_entry(
    inst: &crate::clap::host::ClapPluginInstance,
    mapping: &crate::midi::MidiCcMapping,
) -> Option<crate::midi::filter::ResolvedMappingEntry> {
    let instance_id = mapping.target.instance_id;
    let port_index = mapping.target.port_index;
    let p = inst.params.iter().find(|p| p.port_index == port_index)?;
    Some(crate::midi::filter::ResolvedMappingEntry {
        port_updates: inst.port_updates.clone(),
        port_index,
        instance_id,
        min: p.min as f32,
        max: p.max as f32,
        mode: mapping.mode,
        source: mapping.source.clone(),
        is_logarithmic: false,
        is_toggle: p.is_toggle,
        step_count: p.step_count,
    })
}

fn vst3_mapping_entry(
    inst: &crate::vst3::host::Vst3PluginInstance,
    mapping: &crate::midi::MidiCcMapping,
) -> Option<crate::midi::filter::ResolvedMappingEntry> {
    let instance_id = mapping.target.instance_id;
    let port_index = mapping.target.port_index;
    let p = inst.params.iter().find(|p| p.port_index == port_index)?;
    Some(crate::midi::filter::ResolvedMappingEntry {
        port_updates: inst.port_updates.clone(),
        port_index,
        instance_id,
        min: 0.0,
        max: 1.0,
        mode: mapping.mode,
        source: mapping.source.clone(),
        is_logarithmic: false,
        is_toggle: p.is_toggle,
        step_count: p.step_count,
    })
}

fn vst2_mapping_entry(
    inst: &crate::vst2::host::Vst2PluginInstance,
    mapping: &crate::midi::MidiCcMapping,
) -> Option<crate::midi::filter::ResolvedMappingEntry> {
    let instance_id = mapping.target.instance_id;
    let port_index = mapping.target.port_index;
    let p = inst.params.iter().find(|p| p.port_index == port_index)?;
    Some(crate::midi::filter::ResolvedMappingEntry {
        port_updates: inst.port_updates.clone(),
        port_index,
        instance_id,
        min: 0.0,
        max: 1.0,
        mode: mapping.mode,
        source: mapping.source.clone(),
        is_logarithmic: false,
        is_toggle: p.is_toggle,
        step_count: p.step_count,
    })
}

fn ladspa_mapping_entry(
    inst: &crate::ladspa::host::LadspaPluginInstance,
    mapping: &crate::midi::MidiCcMapping,
) -> Option<crate::midi::filter::ResolvedMappingEntry> {
    let instance_id = mapping.target.instance_id;
    let port_index = mapping.target.port_index;
    let p = inst.params.iter().find(|p| p.port_index == port_index)?;
    Some(crate::midi::filter::ResolvedMappingEntry {
        port_updates: inst.port_updates.clone(),
        port_index,
        instance_id,
        min: p.meta.min,
        max: p.meta.max,
        mode: mapping.mode,
        source: mapping.source.clone(),
        is_logarithmic: p.meta.logarithmic && p.meta.min > 0.0 && p.meta.max > p.meta.min,
        is_toggle: p.meta.toggled,
        step_count: p.meta.steps,
    })
}
