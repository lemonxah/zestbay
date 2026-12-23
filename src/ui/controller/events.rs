use super::*;
use std::ops::ControlFlow;

mod deferred_work;
mod graph_changes;
mod housekeeping;
mod midi_mappings;
mod plugin_failures;
mod plugin_lifecycle;
mod plugin_parameters;
mod reconnect;
mod tray_requests;

#[derive(Default)]
struct EventTick {
    changed: bool,
    link_changed: bool,
    errors: Vec<String>,
    param_updates: Vec<(u64, u32, f32)>,
}

impl AppController {
    pub fn poll_events(mut self: Pin<&mut Self>) {
        self.as_mut().poll_other_sources();

        let mut tick = EventTick::default();
        let plugin_events = self.as_mut().drain_pipewire_events(&mut tick);
        for event in plugin_events {
            self.as_mut().handle_plugin_event(event, &mut tick);
        }
        self.as_mut().finish_state_waits();

        self.as_mut().note_graph_counter(&mut tick);
        self.as_mut().schedule_work_after_changes(&tick);

        let rule_settle_ms = self.rust().prefs.rule_settle_ms;
        self.as_mut().apply_rules_when_settled(rule_settle_ms);
        self.as_mut().persist_params_when_due();
        self.as_mut().retry_links_when_due(rule_settle_ms);
        self.as_mut().advance_subgraph_work();
        self.as_mut().persist_links_when_due();

        if self.as_mut().serve_tray_requests().is_break() {
            return;
        }

        self.as_mut().give_up_on_overdue_reconnect(&mut tick);
        self.as_mut().report_errors(&mut tick);
        self.as_mut().abandon_overdue_restore();
        self.as_mut().maybe_autosave_plugin_states();

        self.as_mut().publish_graph_changes(&tick);
        self.as_mut().publish_param_updates(tick);
        self.as_mut().sync_volume_tray();
        self.as_mut().poll_hw_memory();
    }

    fn drain_pipewire_events(mut self: Pin<&mut Self>, tick: &mut EventTick) -> Vec<PluginEvent> {
        let mut plugin_events: Vec<PluginEvent> = Vec::new();

        let has_events = self.rust().event_rx.is_some();
        if has_events {
            let rx = self.as_mut().rust_mut().event_rx.take();
            if let Some(rx) = rx {
                let mut stashed = std::mem::take(&mut self.as_mut().rust_mut().stashed_events);
                while let Some(event) = stashed.pop_front().or_else(|| rx.try_recv().ok()) {
                    self.as_mut()
                        .handle_pipewire_event(event, tick, &mut plugin_events);
                }
                self.as_mut().rust_mut().event_rx = Some(rx);
            }
        }

        plugin_events
    }

    fn handle_pipewire_event(
        mut self: Pin<&mut Self>,
        event: PwEvent,
        tick: &mut EventTick,
        plugin_events: &mut Vec<PluginEvent>,
    ) {
        match event {
            PwEvent::NodeChanged(_) => {
                tick.changed = true;
                self.as_mut().end_pipewire_reconnect();
            }
            PwEvent::Connected => {
                tick.changed = true;
                self.as_mut().end_pipewire_reconnect();
            }
            PwEvent::NodeRemoved(_)
            | PwEvent::PortChanged(_)
            | PwEvent::PortRemoved { .. }
            | PwEvent::BatchComplete
            | PwEvent::DevicesChanged => {
                tick.changed = true;
            }
            PwEvent::LinkChanged(_) | PwEvent::LinkRemoved(_) => {
                tick.changed = true;
                tick.link_changed = true;
            }
            PwEvent::Error(msg) => self.handle_pipewire_error(msg, tick),
            PwEvent::QuantumLimited { device, frames } => {
                self.announce_quantum_limit(&device, frames)
            }
            PwEvent::Clock(status) => self.set_clock(status),
            PwEvent::Plugin(plugin_event) => {
                plugin_events.push(plugin_event);
            }
        }
    }

    fn handle_plugin_event(self: Pin<&mut Self>, event: PluginEvent, tick: &mut EventTick) {
        match event {
            PluginEvent::PluginAdded {
                instance_id,
                pw_node_id,
                display_name,
            } => self.handle_plugin_added(instance_id, pw_node_id, display_name, tick),
            PluginEvent::PluginRemoved { instance_id } => {
                self.handle_plugin_removed(instance_id, tick)
            }
            PluginEvent::ParameterChanged {
                instance_id,
                port_index,
                value,
            } => self.handle_parameter_changed(instance_id, port_index, value, tick),
            PluginEvent::ParametersDescribed {
                instance_id,
                params,
            } => self.handle_parameters_described(instance_id, params, tick),
            PluginEvent::OutputChanged { instance_id, output } => {
                if let Some(ref mut mgr) = self.rust_mut().plugin_manager {
                    mgr.update_output(instance_id, output);
                }
            }
            PluginEvent::PluginSkipped { instance_id } => {
                self.handle_plugin_skipped(instance_id, tick)
            }
            PluginEvent::PluginDied {
                instance_id,
                reason,
                will_restart,
                held,
            } => self.handle_plugin_died(instance_id, reason, will_restart, held, tick),
            PluginEvent::CpuSnapshot { .. }
            | PluginEvent::SignalChanged { .. }
            | PluginEvent::LatencyChanged { .. } => {}
            PluginEvent::PluginUiOpened { instance_id } => {
                log::info!("LV2 plugin UI opened: instance={}", instance_id);
            }
            PluginEvent::PluginUiClosed { instance_id } => {
                log::info!("LV2 plugin UI closed: instance={}", instance_id);
            }
            PluginEvent::PluginError {
                instance_id,
                message,
                fatal,
            } => self.handle_plugin_error(instance_id, message, fatal, tick),
            PluginEvent::MidiLearnStarted {
                instance_id,
                port_index,
            } => self.handle_midi_learn_started(instance_id, port_index),
            PluginEvent::MidiLearnCancelled => self.handle_midi_learn_cancelled(),
            PluginEvent::MidiMappingAdded(ref mapping) => self.handle_midi_mapping_added(mapping),
            PluginEvent::MidiMappingRemoved(ref source) => self.handle_midi_mapping_removed(source),
            PluginEvent::MidiMappingConflict {
                ref source,
                existing_label,
            } => self.handle_midi_mapping_conflict(source, existing_label),
            PluginEvent::PluginStatesDone => self.handle_plugin_states_done(),
            PluginEvent::GraphTempo { meter } => self.show_graph_tempo(meter),
            PluginEvent::PluginStateSaved {
                instance_id,
                lv2_state,
                blob,
            } => self.handle_plugin_state_saved(instance_id, lv2_state, blob),
            PluginEvent::MidiCcReceived {
                device_name,
                channel,
                cc,
                message_type,
            } => self.handle_midi_cc_received(device_name, channel, cc, message_type),
        }
    }
}
