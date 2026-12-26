use super::*;
use zest_host::ui_events::{UiEvent, UiEvents};

fn forward_ui_event(event: UiEvent, event_tx: &Sender<PwEvent>, cmd_tx: &Sender<PwCommand>) {
    let event = match event {
        UiEvent::Opened { instance_id } => PluginEvent::PluginUiOpened { instance_id },
        UiEvent::Closed { instance_id } => PluginEvent::PluginUiClosed { instance_id },
        UiEvent::Failed { instance_id, message } => PluginEvent::PluginError {
            instance_id: Some(instance_id),
            message,
            fatal: false,
        },
        UiEvent::ParameterSet { instance_id, port_index, value } => {
            let _ = cmd_tx.send(PwCommand::SetPluginParameter { instance_id, port_index, value });
            return;
        }
    };
    let _ = event_tx.send(PwEvent::Plugin(event));
}

impl Host {
    pub(crate) fn ui_events(&self) -> UiEvents {
        let event_tx = self.event_tx.clone();
        let cmd_tx = self.cmd_tx.clone();
        UiEvents::new(move |event| forward_ui_event(event, &event_tx, &cmd_tx))
    }

    pub(crate) fn open_plugin_ui(&self, instance_id: u64) {
        if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
            let plugin_uri = inst.plugin_uri.clone();
            let port_updates = inst.port_updates.clone();
            let control_values: Vec<(usize, f32)> = inst
                .get_parameters()
                .iter()
                .map(|p| (p.port_index, p.value))
                .collect();
            let lv2_handle = inst.lv2_handle_ptr();
            let extension_data_fn = inst.extension_data_fn();
            crate::lv2::ui::open_plugin_ui(
                &plugin_uri,
                instance_id,
                self.ui_events(),
                control_values,
                port_updates,
                self.urid_mapper.clone(),
                lv2_handle,
                extension_data_fn,
            );
        } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
            let plugin_ptr = inst.plugin_ptr();
            let display_name = inst.display_name.clone();
            unsafe {
                crate::clap::ui::open_clap_gui(
                    plugin_ptr,
                    instance_id,
                    &display_name,
                    &self.ui_events(),
                );
            }
        } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
            let controller_ptr = inst.controller_ptr();
            let display_name = inst.display_name.clone();
            unsafe {
                crate::vst3::ui::open_vst3_gui(
                    controller_ptr,
                    instance_id,
                    &display_name,
                    &self.ui_events(),
                );
            }
        } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
            let effect_ptr = inst.effect_ptr();
            let display_name = inst.display_name.clone();
            unsafe {
                crate::vst2::ui::open_vst2_gui(
                    effect_ptr,
                    instance_id,
                    &display_name,
                    &self.ui_events(),
                );
            }
        }
    }

    pub(crate) fn close_plugin_ui(&self, instance_id: u64) {
        if !self.is_non_lv2_instance(instance_id) {
            let _ = crate::lv2::ui::close_plugin_ui(instance_id);
        }
        let events = self.ui_events();
        crate::clap::ui::close_clap_gui(instance_id, &events);
        crate::vst3::ui::close_vst3_gui(instance_id, &events);
        crate::vst2::ui::close_vst2_gui(instance_id, &events);
    }
}
