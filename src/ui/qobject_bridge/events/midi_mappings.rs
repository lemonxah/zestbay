use super::*;

impl qobject::AppController {
    pub(super) fn handle_midi_learn_started(
        mut self: Pin<&mut Self>,
        instance_id: u64,
        port_index: usize,
    ) {
        log::info!(
            "MIDI learn started: instance={} port={}",
            instance_id,
            port_index
        );
        self.as_mut()
            .midi_learn_started(instance_id, port_index as u32);
    }

    pub(super) fn handle_midi_learn_cancelled(mut self: Pin<&mut Self>) {
        log::info!("MIDI learn cancelled");
        self.as_mut().midi_learn_cancelled();
    }

    pub(super) fn handle_midi_mapping_added(
        mut self: Pin<&mut Self>,
        mapping: &crate::midi::MidiCcMapping,
    ) {
        log::info!(
            "MIDI mapping added: {:?} -> {:?}",
            mapping.source,
            mapping.target
        );
        let replaced: Vec<crate::midi::MidiCcTarget> = self
            .rust()
            .midi_mappings
            .iter()
            .filter(|m| m.source == mapping.source && m.target != mapping.target)
            .map(|m| m.target.clone())
            .collect();
        self.as_mut()
            .rust_mut()
            .midi_mappings
            .retain(|m| m.target != mapping.target && m.source != mapping.source);
        self.as_mut().rust_mut().midi_mappings.push(mapping.clone());
        if self
            .rust()
            .last_learned_mapping
            .as_ref()
            .is_some_and(|m| m.source == mapping.source)
        {
            self.as_mut().rust_mut().last_learned_mapping = None;
        }
        self.as_mut().persist_midi();
        for t in replaced {
            self.as_mut()
                .midi_mapping_removed(t.instance_id, t.port_index as u32);
        }
        let json = serde_json::to_string(mapping).unwrap_or_else(|_| "{}".to_string());
        self.as_mut().midi_mapping_added(QString::from(&json));
    }

    pub(super) fn handle_midi_mapping_removed(
        mut self: Pin<&mut Self>,
        source: &crate::midi::MidiCcSource,
    ) {
        log::info!("MIDI mapping removed: {:?}", source);
        let removed: Vec<(u64, u32)> = self
            .rust()
            .midi_mappings
            .iter()
            .filter(|m| m.source == *source)
            .map(|m| (m.target.instance_id, m.target.port_index as u32))
            .collect();
        let device_gone = self.rust().graph.as_ref().is_some_and(|g| {
            !node_name_present(g, &g.get_all_nodes(), &source.device_name)
        });
        if device_gone {
            let gone: Vec<crate::midi::MidiCcMapping> = self
                .rust()
                .midi_mappings
                .iter()
                .filter(|m| m.source == *source)
                .cloned()
                .collect();
            let mut rust = self.as_mut().rust_mut();
            rust.dormant_midi_mappings.retain(|m| m.source != *source);
            rust.dormant_midi_mappings.extend(gone);
        }
        self.as_mut()
            .rust_mut()
            .midi_mappings
            .retain(|m| m.source != *source);
        self.as_mut().persist_midi();
        for (iid, pidx) in removed {
            self.as_mut().midi_mapping_removed(iid, pidx);
        }
    }

    pub(super) fn handle_midi_mapping_conflict(
        mut self: Pin<&mut Self>,
        source: &crate::midi::MidiCcSource,
        existing_label: String,
    ) {
        log::warn!(
            "MIDI mapping conflict: {:?} already assigned to '{}'",
            source,
            existing_label
        );
        let learned = self.as_mut().rust_mut().last_learned_mapping.take();
        self.as_mut().rust_mut().pending_conflict_mapping =
            learned.filter(|m| m.source == *source);
        let source_json =
            serde_json::to_string(source).unwrap_or_else(|_| "{}".to_string());
        self.as_mut().midi_mapping_conflict(
            QString::from(&source_json),
            QString::from(existing_label.as_str()),
        );
    }

    pub(super) fn handle_midi_cc_received(
        mut self: Pin<&mut Self>,
        device_name: String,
        channel: u8,
        cc: u8,
        message_type: crate::midi::MidiMessageType,
    ) {
        if let Some((instance_id, port_index, label, mode)) =
            self.as_mut().rust_mut().midi_learn_target.take()
        {
            let mapping = crate::midi::MidiCcMapping {
                source: crate::midi::MidiCcSource {
                    device_name: device_name.clone(),
                    channel: Some(channel),
                    cc,
                    message_type,
                },
                target: crate::midi::MidiCcTarget {
                    instance_id,
                    port_index,
                },
                mode,
                label,
            };
            self.as_mut().rust_mut().last_learned_mapping = Some(mapping.clone());
            if let Some(ref tx) = self.rust().cmd_tx {
                let _ = tx.send(PwCommand::CancelMidiLearn);
                let _ = tx.send(PwCommand::AddMidiMapping(mapping));
            }
        }
    }
}
