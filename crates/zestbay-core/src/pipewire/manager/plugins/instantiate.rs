use super::*;

impl Host {
    pub(super) fn try_instantiate(&self, req: &AddRequest, sr: f64) -> Option<String> {
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match req.format.as_str() {
                "CLAP" => self.instantiate_clap(req, sr),
                "VST3" => self.instantiate_vst3(req, sr),
                "VST2" => self.instantiate_vst2(req, sr),
                "LADSPA" => self.instantiate_ladspa(req, sr),
                _ => self.instantiate_lv2(req, sr),
            }));

        match result {
            Ok(Ok(())) => None,
            Ok(Err(msg)) => Some(msg),
            Err(panic_info) => {
                let panic_msg = if let Some(s) = panic_info.downcast_ref::<&str>() {
                    s.to_string()
                } else if let Some(s) = panic_info.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "unknown panic".to_string()
                };
                Some(format!(
                    "Plugin panicked during instantiation: {}",
                    panic_msg
                ))
            }
        }
    }

    pub(crate) fn instantiate_lv2(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let (world, lilv_plugin) = crate::lv2::find_in_thread_world(&req.plugin_uri)
            .ok_or_else(|| format!("Plugin not found: {}", req.plugin_uri))?;
        let plugin_info = crate::lv2::scanner::plugin_info(&world, &lilv_plugin)
            .ok_or_else(|| format!("Failed to parse plugin info: {}", req.plugin_uri))?;

        let mut inst = unsafe {
            crate::lv2::host::Lv2PluginInstance::new(
                &world,
                &lilv_plugin,
                &plugin_info,
                sr,
                self.quantum.get(),
                &self.urid_mapper,
                &crate::session::dir(),
            )
        }
        .ok_or_else(|| load_failure(&req.plugin_uri, crate::lv2::library_path(&lilv_plugin)))?;

        restore_lv2_settings(&mut inst, req);

        let has_midi_in = plugin_info
            .ports
            .iter()
            .any(|p| p.port_type == crate::plugin::types::PluginPortType::AtomInput);
        let midi_outputs = inst.midi_output_names.clone();
        let instance_rc = Rc::new(inst);

        let filter_config = crate::plugin::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: plugin_info.audio_inputs,
            audio_outputs: plugin_info.audio_outputs,
            has_midi_in,
            midi_outputs,
            enabled: req.enabled,
            hold: req.hold,
            midi_ports: true,
        };
        let filter = crate::plugin::filters::Lv2FilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create filter node: {}", e))?;

        self.lv2_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.lv2_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    pub(crate) fn instantiate_clap(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::clap::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("CLAP plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::clap::host::ClapPluginInstance::new(
                &info.library_path,
                crate::clap::scanner::clap_id(&info),
                &info,
                sr,
                req.plugin_state.as_deref(),
            )
        }
        .ok_or_else(|| load_failure(&req.plugin_uri, Some(info.library_path.clone().into())))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::plugin::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: inst.midi_output_names.clone(),
            enabled: req.enabled,
            hold: req.hold,
            midi_ports: true,
        };
        let instance_rc = Rc::new(inst);
        let filter = crate::plugin::filters::ClapFilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create CLAP filter node: {}", e))?;

        self.clap_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.clap_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    pub(crate) fn instantiate_vst3(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::vst3::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("VST3 plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::vst3::host::Vst3PluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                req.plugin_state.as_deref(),
            )
        }
        .ok_or_else(|| load_failure(&req.plugin_uri, Some(info.library_path.clone().into())))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::plugin::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: inst.midi_output_names.clone(),
            enabled: req.enabled,
            hold: req.hold,
            midi_ports: true,
        };
        let instance_rc = Rc::new(inst);
        let filter = crate::plugin::filters::Vst3FilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create VST3 filter node: {}", e))?;

        self.vst3_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.vst3_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    pub(crate) fn instantiate_vst2(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::vst2::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("VST2 plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::vst2::host::Vst2PluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                req.plugin_state.as_deref(),
            )
        }
        .ok_or_else(|| load_failure(&req.plugin_uri, Some(info.library_path.clone().into())))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::plugin::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: Vec::new(),
            enabled: req.enabled,
            hold: req.hold,
            midi_ports: true,
        };
        let instance_rc = Rc::new(inst);
        let filter = crate::plugin::filters::Vst2FilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create VST2 filter node: {}", e))?;

        self.vst2_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.vst2_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    pub(crate) fn instantiate_ladspa(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::ladspa::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("LADSPA plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::ladspa::host::LadspaPluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                None,
            )
        }
        .ok_or_else(|| load_failure(&req.plugin_uri, Some(info.library_path.clone().into())))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::plugin::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: Vec::new(),
            midi_ports: !crate::ladspa::builtin::is_builtin_uri(&req.plugin_uri),
            enabled: req.enabled,
            hold: req.hold,
        };
        let meter_levels = crate::ladspa::builtin::meter_channels(&req.plugin_uri)
            .map(|_| inst.port_updates.clone());
        let instance_rc = Rc::new(inst);
        let filter = crate::plugin::filters::LadspaFilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create LADSPA filter node: {}", e))?;

        self.ladspa_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.ladspa_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        if let Some(updates) = meter_levels {
            crate::ladspa::builtin::register(req.instance_id, updates);
        }
        Ok(())
    }
}

fn restore_lv2_settings(inst: &mut crate::lv2::host::Lv2PluginInstance, req: &AddRequest) {
    if !req.stable_id.is_empty() {
        inst.set_state_scope(&req.stable_id);
    }
    if !req.lv2_state.is_empty() && inst.has_state_interface() {
        log::info!(
            "LV2 state: restoring {} entries for '{}'",
            req.lv2_state.len(),
            req.display_name
        );
        unsafe {
            inst.restore_state(&req.lv2_state);
        }
    }
    for &(port_index, value) in &req.params {
        inst.set_parameter(port_index, value);
    }
    if req.bypassed {
        inst.set_bypassed(true);
    }
}

fn load_failure(plugin_uri: &str, library: Option<std::path::PathBuf>) -> String {
    match library.as_deref().and_then(crate::plugin::library_problem) {
        Some(problem) => format!("Its library could not be loaded ({problem})"),
        None => format!("Failed to instantiate plugin: {plugin_uri}"),
    }
}
