use super::*;
use crate::plugin::types::{ParameterValue, PluginPortInfo, PluginPortType, PortUpdates};

pub(crate) const OUTPUT_PROPERTY_PREFIX: &str = "zestbay.output.";

pub(crate) fn is_state_output(port: &PluginPortInfo) -> bool {
    port.port_type == PluginPortType::ControlOutput && (port.is_toggle || port.step_count > 0)
}

pub(crate) fn output_text(port: &PluginPortInfo, value: f32) -> String {
    if port.is_toggle {
        let on = value > (port.min_value + port.max_value) / 2.0;
        return if on { "1" } else { "0" }.to_string();
    }
    if value.is_finite() {
        format!("{}", value.round() as i64)
    } else {
        "0".to_string()
    }
}

pub(crate) fn changed_outputs(reported: &mut Vec<(usize, f32)>, current: &[(usize, f32)]) -> Vec<(usize, f32)> {
    let mut changed = Vec::new();
    for &(port_index, value) in current {
        match reported.iter_mut().find(|(p, _)| *p == port_index) {
            Some(prev) if prev.1.to_bits() == value.to_bits() => {}
            Some(prev) => {
                prev.1 = value;
                changed.push((port_index, value));
            }
            None => {
                reported.push((port_index, value));
                changed.push((port_index, value));
            }
        }
    }
    changed
}

fn lv2_output_info(port: &crate::lv2::host::ControlPort) -> PluginPortInfo {
    PluginPortInfo {
        index: port.index,
        symbol: port.symbol.clone(),
        name: port.name.clone(),
        port_type: PluginPortType::ControlOutput,
        default_value: port.default,
        min_value: port.min,
        max_value: port.max,
        is_toggle: port.is_toggle,
        step_count: port.step_count,
        is_logarithmic: port.is_logarithmic,
    }
}

fn read_outputs(updates: &PortUpdates, ports: &[PluginPortInfo]) -> Vec<(usize, f32)> {
    ports
        .iter()
        .filter_map(|port| {
            let slot = updates.control_outputs.iter().find(|s| s.port_index == port.index)?;
            Some((port.index, slot.value.load()))
        })
        .collect()
}

impl Host {
    pub(crate) fn report_output_changes(&self) {
        let mut watched: Vec<(u64, Vec<PluginPortInfo>)> = Vec::new();
        for (id, inst) in self.lv2_instances.borrow().iter() {
            let ports: Vec<PluginPortInfo> = inst
                .control_outputs
                .iter()
                .map(lv2_output_info)
                .filter(is_state_output)
                .collect();
            if !ports.is_empty() {
                watched.push((*id, ports));
            }
        }
        for (id, meta) in self.meta.borrow().iter() {
            if !self.ladspa_instances.borrow().contains_key(id) {
                continue;
            }
            let ports: Vec<PluginPortInfo> = meta
                .scan_info
                .iter()
                .flat_map(|info| info.ports.iter())
                .filter(|p| is_state_output(p))
                .cloned()
                .collect();
            if !ports.is_empty() {
                watched.push((*id, ports));
            }
        }
        for (instance_id, ports) in watched {
            let current = if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
                read_outputs(&inst.port_updates, &ports)
            } else if let Some(inst) = self.ladspa_instances.borrow().get(&instance_id) {
                read_outputs(&inst.port_updates, &ports)
            } else {
                continue;
            };
            let changed = {
                let mut reported = self.reported_outputs.borrow_mut();
                changed_outputs(reported.entry(instance_id).or_default(), &current)
            };
            if changed.is_empty() {
                continue;
            }
            let props: Vec<(String, String)> = changed
                .iter()
                .filter_map(|&(index, value)| {
                    let port = ports.iter().find(|p| p.index == index)?;
                    Some((format!("{OUTPUT_PROPERTY_PREFIX}{}", port.symbol), output_text(port, value)))
                })
                .collect();
            self.update_filter_properties(instance_id, &props);
            for (index, value) in changed {
                let Some(port) = ports.iter().find(|p| p.index == index) else {
                    continue;
                };
                let _ = self.event_tx.send(PwEvent::Plugin(PluginEvent::OutputChanged {
                    instance_id,
                    output: ParameterValue {
                        port_index: port.index,
                        symbol: port.symbol.clone(),
                        name: port.name.clone(),
                        value,
                        min: port.min_value,
                        max: port.max_value,
                        default: port.default_value,
                        is_toggle: port.is_toggle,
                    },
                }));
            }
        }
    }

    fn update_filter_properties(&self, instance_id: u64, props: &[(String, String)]) {
        if let Some(filter) = self.lv2_filters.borrow().get(&instance_id) {
            filter.update_node_properties(props);
        } else if let Some(filter) = self.ladspa_filters.borrow().get(&instance_id) {
            filter.update_node_properties(props);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(index: usize, is_toggle: bool, step_count: u32, port_type: PluginPortType) -> PluginPortInfo {
        PluginPortInfo {
            index,
            symbol: format!("p{index}"),
            name: format!("P{index}"),
            port_type,
            default_value: 0.0,
            min_value: 0.0,
            max_value: if is_toggle { 1.0 } else { 4.0 },
            is_toggle,
            step_count,
            is_logarithmic: false,
        }
    }

    #[test]
    fn only_state_outputs_are_published() {
        assert!(is_state_output(&port(0, true, 0, PluginPortType::ControlOutput)));
        assert!(is_state_output(&port(1, false, 4, PluginPortType::ControlOutput)));
        assert!(!is_state_output(&port(2, false, 0, PluginPortType::ControlOutput)));
        assert!(!is_state_output(&port(3, true, 0, PluginPortType::ControlInput)));
    }

    #[test]
    fn outputs_are_written_as_whole_numbers() {
        let toggle = port(0, true, 0, PluginPortType::ControlOutput);
        assert_eq!(output_text(&toggle, 0.9), "1");
        assert_eq!(output_text(&toggle, 0.1), "0");
        let stepped = port(1, false, 4, PluginPortType::ControlOutput);
        assert_eq!(output_text(&stepped, 2.6), "3");
        assert_eq!(output_text(&stepped, f32::NAN), "0");
    }

    #[test]
    fn the_first_reading_and_each_change_are_reported() {
        let mut reported = Vec::new();
        assert_eq!(changed_outputs(&mut reported, &[(5, 0.0)]), vec![(5, 0.0)]);
        assert!(changed_outputs(&mut reported, &[(5, 0.0)]).is_empty());
        assert_eq!(changed_outputs(&mut reported, &[(5, 1.0)]), vec![(5, 1.0)]);
    }
}
