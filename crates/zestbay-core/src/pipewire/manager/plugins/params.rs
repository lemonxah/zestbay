use super::*;

impl Host {
    pub(crate) fn set_plugin_parameter(&self, instance_id: u64, port_index: usize, value: f32) {
        let applied: Option<Option<f32>> =
            if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
                inst.set_parameter(port_index, value);
                Some(slot_value(&inst.port_updates, port_index))
            } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
                inst.set_parameter(port_index, value);
                Some(slot_value(&inst.port_updates, port_index))
            } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
                inst.set_parameter(port_index, value);
                Some(slot_value(&inst.port_updates, port_index))
            } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
                inst.set_parameter(port_index, value);
                Some(slot_value(&inst.port_updates, port_index))
            } else if let Some(inst) = self.ladspa_instances.borrow().get(&instance_id) {
                inst.set_parameter(port_index, value);
                Some(slot_value(&inst.port_updates, port_index))
            } else {
                None
            };
        match applied {
            Some(Some(value)) => {
                if let Some(prev) = self.reported_params.borrow_mut().get_mut(&instance_id)
                {
                    upsert_param(prev, port_index, value);
                }
                let _ =
                    self.event_tx
                        .send(PwEvent::Plugin(PluginEvent::ParameterChanged {
                            instance_id,
                            port_index,
                            value,
                        }));
            }
            Some(None) => {}
            None => {
                self.patch_queued_add(instance_id, |req| {
                    upsert_param(&mut req.params, port_index, value)
                });
            }
        }
    }

    pub(crate) fn report_param_changes(&self, now: Instant) {
        if now.duration_since(self.last_param_report.get()) < PARAM_REPORT_INTERVAL {
            return;
        }
        self.last_param_report.set(now);
        self.report_output_changes();

        let mut current: Vec<(u64, Vec<(usize, f32)>)> = Vec::new();
        for (id, inst) in self.lv2_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.port_updates)));
        }
        for (id, inst) in self.clap_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.port_updates)));
        }
        for (id, inst) in self.vst3_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.port_updates)));
        }
        for (id, inst) in self.vst2_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.port_updates)));
        }
        for (id, inst) in self.ladspa_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.port_updates)));
        }

        let mut reported = self.reported_params.borrow_mut();
        for (instance_id, values) in current {
            let Some(prev) = reported.get_mut(&instance_id) else {
                reported.insert(instance_id, values);
                continue;
            };
            for (port_index, value) in diff_params(prev, &values) {
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::ParameterChanged {
                        instance_id,
                        port_index,
                        value,
                    }));
            }
        }
    }
}

pub(crate) fn slot_values(updates: &crate::plugin::types::PortUpdates) -> Vec<(usize, f32)> {
    updates
        .control_inputs
        .iter()
        .map(|s| (s.port_index, s.value.load()))
        .collect()
}

pub(crate) fn slot_value(updates: &crate::plugin::types::PortUpdates, port_index: usize) -> Option<f32> {
    updates
        .control_inputs
        .iter()
        .find(|s| s.port_index == port_index)
        .map(|s| s.value.load())
}

pub(crate) fn upsert_param(params: &mut Vec<(usize, f32)>, port_index: usize, value: f32) {
    match params.iter_mut().find(|(p, _)| *p == port_index) {
        Some(entry) => entry.1 = value,
        None => params.push((port_index, value)),
    }
}

pub(crate) fn diff_params(reported: &mut Vec<(usize, f32)>, current: &[(usize, f32)]) -> Vec<(usize, f32)> {
    let same_ports =
        reported.len() == current.len() && reported.iter().zip(current).all(|(a, b)| a.0 == b.0);
    if !same_ports {
        *reported = current.to_vec();
        return Vec::new();
    }
    let mut changed = Vec::new();
    for (prev, &(port_index, value)) in reported.iter_mut().zip(current) {
        if prev.1.to_bits() != value.to_bits() {
            prev.1 = value;
            changed.push((port_index, value));
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn diff_params_reports_only_changes() {
        let mut reported = vec![(0, 0.5), (1, 1.0)];
        assert!(diff_params(&mut reported, &[(0, 0.5), (1, 1.0)]).is_empty());
        assert_eq!(
            diff_params(&mut reported, &[(0, 0.25), (1, 1.0)]),
            vec![(0, 0.25)]
        );
        assert_eq!(reported, vec![(0, 0.25), (1, 1.0)]);
        assert!(diff_params(&mut reported, &[(0, 0.25), (1, 1.0)]).is_empty());
    }

    #[test]
    fn diff_params_resets_when_ports_change() {
        let mut reported = vec![(0, 0.5)];
        assert!(diff_params(&mut reported, &[(0, 0.1), (1, 0.2)]).is_empty());
        assert_eq!(reported, vec![(0, 0.1), (1, 0.2)]);
    }

    #[test]
    fn upsert_param_replaces_or_appends() {
        let mut params = vec![(3, 1.0)];
        upsert_param(&mut params, 3, 2.0);
        upsert_param(&mut params, 5, 0.5);
        assert_eq!(params, vec![(3, 2.0), (5, 0.5)]);
    }
}
