use super::*;

pub(super) struct BusLayout {
    pub(super) input_bus_channels: Vec<usize>,
    pub(super) output_bus_channels: Vec<usize>,
    pub(super) audio_input_channels: usize,
    pub(super) audio_output_channels: usize,
    pub(super) has_midi_in: bool,
    pub(super) midi_output_names: Vec<String>,
}

pub(super) unsafe fn activate_buses(
    component: &vst3::ComPtr<IComponent>,
    plugin_info: &PluginInfo,
) -> BusLayout {
    unsafe {
        let input_bus_channels = bus_channels(component, K_INPUT);
        let output_bus_channels = bus_channels(component, K_OUTPUT);
        for (dir, n) in [(K_INPUT, input_bus_channels.len()), (K_OUTPUT, output_bus_channels.len())] {
            for idx in 0..n as i32 {
                component.activateBus(K_AUDIO, dir, idx, 1);
            }
        }
        let audio_input_channels: usize = input_bus_channels.iter().sum();
        let audio_output_channels: usize = output_bus_channels.iter().sum();

        let n_event_in = component.getBusCount(K_EVENT, K_INPUT);
        let n_event_out = component.getBusCount(K_EVENT, K_OUTPUT);
        let has_midi_in = n_event_in > 0;
        let midi_output_names: Vec<String> = (0..n_event_out)
            .map(|idx| {
                let mut info: BusInfo = std::mem::zeroed();
                if component.getBusInfo(K_EVENT, K_OUTPUT, idx, &mut info) == kResultOk {
                    read_string128(&info.name)
                } else {
                    String::new()
                }
            })
            .collect();
        for idx in 0..n_event_in {
            component.activateBus(K_EVENT, K_INPUT, idx, 1);
        }
        for idx in 0..n_event_out {
            component.activateBus(K_EVENT, K_OUTPUT, idx, 1);
        }

        log::info!(
            "VST3: {} — audio {}/{}, midi_in={}, midi_outs={}",
            plugin_info.name,
            audio_input_channels,
            audio_output_channels,
            has_midi_in,
            midi_output_names.len(),
        );

        BusLayout {
            input_bus_channels,
            output_bus_channels,
            audio_input_channels,
            audio_output_channels,
            has_midi_in,
            midi_output_names,
        }
    }
}

pub(super) unsafe fn bus_channels(component: &vst3::ComPtr<IComponent>, dir: i32) -> Vec<usize> {
    unsafe {
        let mut out = Vec::new();
        for idx in 0..component.getBusCount(K_AUDIO, dir) {
            let mut info: BusInfo = std::mem::zeroed();
            if component.getBusInfo(K_AUDIO, dir, idx, &mut info) == kResultOk {
                out.push(info.channelCount.max(0) as usize);
            }
        }
        out
    }
}
