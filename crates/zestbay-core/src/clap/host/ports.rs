use super::*;

pub(super) struct PortLayout {
    pub(super) input_port_channels: Vec<usize>,
    pub(super) output_port_channels: Vec<usize>,
    pub(super) audio_input_channels: usize,
    pub(super) audio_output_channels: usize,
    pub(super) has_midi_in: bool,
    pub(super) midi_output_names: Vec<String>,
}

pub(super) unsafe fn query_port_layout(
    plugin_ptr: *const clap_plugin,
    plugin_info: &PluginInfo,
) -> PortLayout {
    unsafe {
        let (input_port_channels, output_port_channels) = query_audio_ports(plugin_ptr);
        let audio_input_channels: usize = input_port_channels.iter().sum();
        let audio_output_channels: usize = output_port_channels.iter().sum();

        let (mut has_midi_in, midi_output_names) = query_note_ports(plugin_ptr);

        if !has_midi_in && plugin_info.category == PluginCategory::Instrument {
            has_midi_in = true;
        }

        log::info!(
            "CLAP: {} — audio {}/{}, midi_in={}, midi_outs={}",
            plugin_info.name,
            audio_input_channels,
            audio_output_channels,
            has_midi_in,
            midi_output_names.len(),
        );

        PortLayout {
            input_port_channels,
            output_port_channels,
            audio_input_channels,
            audio_output_channels,
            has_midi_in,
            midi_output_names,
        }
    }
}

pub(super) unsafe fn query_audio_ports(plugin: *const clap_plugin) -> (Vec<usize>, Vec<usize>) {
    unsafe {
        let mut ins = Vec::new();
        let mut outs = Vec::new();
        let ext = get_plugin_ext::<clap_sys::ext::audio_ports::clap_plugin_audio_ports>(
            plugin,
            clap_sys::ext::audio_ports::CLAP_EXT_AUDIO_PORTS,
        );
        if ext.is_null() {
            return (ins, outs);
        }
        let ap = &*ext;
        let (Some(count_fn), Some(get_fn)) = (ap.count, ap.get) else {
            return (ins, outs);
        };
        for (is_input, list) in [(true, &mut ins), (false, &mut outs)] {
            for idx in 0..count_fn(plugin, is_input) {
                let mut info: clap_sys::ext::audio_ports::clap_audio_port_info = std::mem::zeroed();
                if get_fn(plugin, idx, is_input, &mut info) {
                    list.push(info.channel_count as usize);
                }
            }
        }
        (ins, outs)
    }
}

unsafe fn query_note_ports(plugin_ptr: *const clap_plugin) -> (bool, Vec<String>) {
    unsafe {
        let plugin_ref = &*plugin_ptr;
        let mut has_midi_in = false;
        let mut midi_output_names = Vec::new();
        if let Some(get_ext) = plugin_ref.get_extension {
            let ext = get_ext(
                plugin_ptr,
                clap_sys::ext::note_ports::CLAP_EXT_NOTE_PORTS.as_ptr(),
            );
            if !ext.is_null() {
                let note_ports =
                    &*(ext as *const clap_sys::ext::note_ports::clap_plugin_note_ports);
                if let Some(count_fn) = note_ports.count {
                    has_midi_in = count_fn(plugin_ptr, true) > 0;
                    for index in 0..count_fn(plugin_ptr, false) {
                        let mut info: clap_sys::ext::note_ports::clap_note_port_info =
                            std::mem::zeroed();
                        let ok = note_ports
                            .get
                            .is_some_and(|get| get(plugin_ptr, index, false, &mut info));
                        midi_output_names.push(if ok {
                            CStr::from_ptr(info.name.as_ptr()).to_string_lossy().into_owned()
                        } else {
                            String::new()
                        });
                    }
                }
            }
        }
        (has_midi_in, midi_output_names)
    }
}
