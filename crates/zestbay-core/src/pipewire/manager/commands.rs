use super::*;

impl Host {
    pub(super) fn handle_command(&self, cmd: PwCommand) {
        let Some(cmd) = self.route_remote(cmd) else {
            return;
        };
        match cmd {
            PwCommand::SetPluginParameter {
                instance_id,
                port_index,
                value,
            } => self.set_plugin_parameter(instance_id, port_index, value),
            PwCommand::ReloadPluginWithState {
                instance_id,
                lv2_state,
                params,
            } => self.reload_plugin_with_state(instance_id, lv2_state, params),
            PwCommand::SetPluginBypass {
                instance_id,
                bypassed,
            } => self.set_plugin_bypass(instance_id, bypassed),
            PwCommand::SetPluginEnabled {
                instance_id,
                enabled,
            } => self.set_plugin_enabled(instance_id, enabled),
            PwCommand::SetPluginHold { instance_id, hold } => self.set_plugin_hold(instance_id, hold),
            PwCommand::SetPluginDelays {
                instance_id,
                inputs,
                outputs,
            } => self.set_plugin_delays(instance_id, &inputs, &outputs),
            PwCommand::RenamePlugin {
                instance_id,
                display_name,
            } => self.rename_plugin(instance_id, display_name),
            PwCommand::StartMidiLearn {
                instance_id,
                port_index,
                ..
            } => self.start_midi_learn(instance_id, port_index),
            PwCommand::CancelMidiLearn => self.cancel_midi_learn(),
            PwCommand::AddMidiMapping(mapping) => self.add_midi_mapping(mapping),
            PwCommand::RemoveMidiMapping(source) => self.remove_midi_mapping(source),
            PwCommand::RemoveMidiMappingsForPlugin { instance_id } => {
                self.remove_midi_mappings_where(|m| m.target.instance_id == instance_id);
            }
            PwCommand::RemoveMidiMappingsForDevice { device_name } => {
                self.remove_midi_mappings_for_device(device_name)
            }
            PwCommand::ReplaceMidiMappings(mappings) => self.replace_midi_mappings(mappings),
            PwCommand::UseLv2Bundle { bundle_uri } => self.use_lv2_bundle(bundle_uri),
            PwCommand::RequestPluginStates => self.send_plugin_states(),
            PwCommand::SetOwnedNode { key, spec } => self.set_owned_node(key, spec),
            PwCommand::SetMediaNames { enabled } => self.set_media_names(enabled),
            PwCommand::ForceQuantum { frames } => self.force_clock("clock.force-quantum", frames),
            PwCommand::ForceRate { rate } => self.force_clock("clock.force-rate", rate),
            PwCommand::ResetXruns => self.reset_xruns(),
            PwCommand::SetTempo(tempo) => self.set_tempo(tempo),
            PwCommand::SetNodeVolume { node_id, volume } => {
                self.set_node_level(node_id, Some(volume), None)
            }
            PwCommand::SetNodeMute { node_id, mute } => self.set_node_level(node_id, None, Some(mute)),
            PwCommand::SetNodeHwVolume { node_id, volume } => {
                self.set_hw_level(node_id, Some(volume), None)
            }
            PwCommand::ResendNodeHwVolume { node_id } => self.resend_hw_level(node_id),
            PwCommand::SetNodeHwMute { node_id, mute } => self.set_hw_level(node_id, None, Some(mute)),
            PwCommand::SetDeviceProfile { device_id, index } => {
                self.set_device_profile(device_id, index)
            }
            PwCommand::Connect {
                output_port_id,
                input_port_id,
            } => self.queue_op(InternalOp::Connect {
                output_port_id,
                input_port_id,
            }),
            PwCommand::Disconnect { link_id } => self.queue_disconnect(link_id),
            PwCommand::AddPlugin {
                plugin_uri,
                instance_id,
                display_name,
                format,
                scan_info,
                lv2_state,
                plugin_state,
                stable_id,
                enabled,
                hold,
            } => {
                self.queue_op(InternalOp::AddPlugin(Box::new(AddRequest {
                    plugin_uri,
                    instance_id,
                    display_name,
                    format,
                    scan_info,
                    stable_id,
                    lv2_state,
                    plugin_state,
                    params: Vec::new(),
                    bypassed: false,
                    enabled,
                    hold,
                    sample_rate: None,
                })))
            }
            PwCommand::RemovePlugin { instance_id } => self.queue_remove_plugin(instance_id),
            PwCommand::OpenPluginUI { instance_id } => {
                self.queue_op(InternalOp::OpenPluginUI { instance_id })
            }
            PwCommand::ClosePluginUI { instance_id } => {
                self.queue_op(InternalOp::ClosePluginUI { instance_id })
            }
        }
    }

    fn use_lv2_bundle(&self, bundle_uri: String) {
        if self.isolated {
            crate::lv2::use_bundle_world(&bundle_uri);
        }
    }

    fn queue_disconnect(&self, link_id: ObjectId) {
        match self.graph.get_link(link_id) {
            Some(link) => self.queue_op(InternalOp::Disconnect {
                link_id,
                output_port_id: link.output_port_id,
                input_port_id: link.input_port_id,
            }),
            None => log::debug!("Disconnect: link {} is not in the graph, ignoring", link_id),
        }
    }

    fn queue_remove_plugin(&self, instance_id: u64) {
        let cancelled = cancel_queued_adds(&mut self.pending_ops.borrow_mut(), instance_id);
        if cancelled > 0 {
            log::info!(
                "Plugin instance {} was removed before it was loaded",
                instance_id
            );
        }
        self.queue_op(InternalOp::RemovePlugin { instance_id })
    }
}
