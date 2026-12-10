use super::*;

impl qobject::AppController {
    pub(super) fn handle_parameter_changed(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        port_index: usize,
        value: f32,
        tick: &mut EventTick,
    ) {
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            mgr.update_parameter(instance_id, port_index, value);
        }
        self.as_mut().rust_mut().params_dirty = true;
        if self.rust().params_dirty_since.is_none() {
            self.as_mut().rust_mut().params_dirty_since = Some(Instant::now());
        }
        let port = port_index as u32;
        if let Some(entry) = tick
            .param_updates
            .iter_mut()
            .find(|(i, p, _)| *i == instance_id && *p == port)
        {
            entry.2 = value;
        } else {
            tick.param_updates.push((instance_id, port, value));
        }
    }

    pub(super) fn handle_parameters_described(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        params: Vec<crate::plugin::types::ParameterValue>,
        tick: &mut EventTick,
    ) {
        tick.changed = true;
        if let Some(ref mut mgr) = self.as_mut().rust_mut().plugin_manager {
            mgr.describe_parameters(instance_id, params);
        }
    }

    pub(super) fn persist_params_when_due(mut self: Pin<&mut Self>) {
        let params_persist_ms = self.rust().prefs.params_persist_ms;
        let should_persist_params = {
            self.rust().params_dirty
                && self
                    .rust()
                    .params_dirty_since
                    .map(|t| t.elapsed() >= Duration::from_millis(params_persist_ms))
                    .unwrap_or(false)
        };
        if should_persist_params {
            self.as_mut().rust_mut().params_dirty = false;
            self.as_mut().rust_mut().params_dirty_since = None;
            persist_active_plugins(self.rust().plugin_manager.as_ref());
        }
    }

    pub(super) fn publish_param_updates(mut self: Pin<&mut Self>, tick: EventTick) {
        let volume_param_moved = !tick.changed
            && tick
                .param_updates
                .iter()
                .any(|(id, port, _)| self.is_volume_param(*id, *port as usize));
        for (instance_id, port_index, value) in tick.param_updates {
            self.as_mut()
                .plugin_parameter_changed(instance_id, port_index, value);
        }
        if volume_param_moved {
            self.as_mut().graph_changed();
        }
    }
}
