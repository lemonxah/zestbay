use super::abi::{self, *};
use crate::clap::scanner::ScanCache;
use crate::plugin::types::*;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

const SCAN_RATE: f64 = 48000.0;

static CACHE: ScanCache = ScanCache::new();

pub fn cached_plugin(uri: &str) -> Option<PluginInfo> {
    if let Some(info) = super::builtin::info(uri) {
        return Some(info.clone());
    }
    CACHE.get(uri)
}

pub(crate) fn discover_plugins() -> Vec<PathBuf> {
    let dirs = crate::plugin::paths::search_dirs(crate::plugin::paths::Format::Ladspa);
    crate::plugin::scan::discover(&dirs, "so", true)
}

pub(crate) fn scan_discovered(paths: &[PathBuf], progress: &(impl Fn() + Sync)) -> Vec<PluginInfo> {
    let mut plugins = crate::plugin::scan::scan_libraries("ladspa", paths, progress);
    plugins.sort_by_cached_key(|p| p.name.to_lowercase());
    let mut seen = HashSet::new();
    plugins.retain(|p| seen.insert(p.uri.clone()));
    CACHE.store(&plugins);
    log::info!("LADSPA: found {} plugins total", plugins.len());
    plugins
}

pub(super) fn plugin_uri(path: &Path, label: &str) -> String {
    format!(
        "ladspa:{}:{}",
        path.file_name().unwrap_or_default().to_string_lossy(),
        label
    )
}

pub(super) fn parse_label(uri: &str) -> Option<&str> {
    let (file, label) = uri.strip_prefix("ladspa:")?.split_once(':')?;
    (!file.is_empty() && !label.is_empty()).then_some(label)
}

pub(crate) fn scan_ladspa_file(path: &Path, plugins: &mut Vec<PluginInfo>) {
    unsafe {
        let Some(lib) = Library::open(path) else {
            return;
        };
        for index in 0..MAX_DESCRIPTORS {
            let desc = lib.descriptor(index);
            if desc.is_null() {
                break;
            }
            if let Some(info) = describe(path, &*desc) {
                plugins.push(info);
            }
        }
        std::mem::forget(lib);
    }
}

pub(super) unsafe fn describe(path: &Path, desc: &Descriptor) -> Option<PluginInfo> {
    unsafe {
        let label = abi::cstr(desc.label);
        let port_count = desc.port_count as usize;
        if label.is_empty()
            || port_count > MAX_PORTS
            || desc.instantiate.is_none()
            || desc.connect_port.is_none()
            || desc.run.is_none()
            || (port_count > 0
                && (desc.port_descriptors.is_null()
                    || desc.port_names.is_null()
                    || desc.port_range_hints.is_null()))
        {
            return None;
        }
        let mut name = abi::cstr(desc.name);
        if name.is_empty() {
            name = label.clone();
        }
        let maker = abi::cstr(desc.maker);

        let DescribedPorts {
            ports,
            audio_inputs,
            audio_outputs,
            control_inputs,
            control_outputs,
        } = describe_ports(desc, port_count);

        let category = category_for(&name, audio_inputs, audio_outputs);
        #[allow(clippy::unnecessary_cast)]
        let unique_id = desc.unique_id as u64;
        Some(PluginInfo {
            uri: plugin_uri(path, &label),
            name,
            format: PluginFormat::Ladspa,
            category,
            author: (!maker.is_empty()).then_some(maker),
            ports,
            audio_inputs,
            audio_outputs,
            control_inputs,
            control_outputs,
            required_features: Vec::new(),
            compatible: audio_inputs + audio_outputs > 0,
            has_ui: false,
            library_path: path.to_string_lossy().into_owned(),
            ladspa_ids: if desc.unique_id != 0 {
                vec![unique_id]
            } else {
                Vec::new()
            },
        })
    }
}

struct DescribedPorts {
    ports: Vec<PluginPortInfo>,
    audio_inputs: usize,
    audio_outputs: usize,
    control_inputs: usize,
    control_outputs: usize,
}

unsafe fn describe_ports(desc: &Descriptor, port_count: usize) -> DescribedPorts {
    let mut ports = Vec::new();
    let (mut ai, mut ao, mut ci, mut co) = (0, 0, 0, 0);
    for i in 0..port_count {
        let flags = unsafe { *desc.port_descriptors.add(i) };
        let mut port_name = unsafe { abi::cstr(*desc.port_names.add(i)) };
        if port_name.is_empty() {
            port_name = format!("Port {}", i + 1);
        }
        let input = flags & PORT_INPUT != 0;
        let output = flags & PORT_OUTPUT != 0;
        let audio = flags & PORT_AUDIO != 0;
        let control = flags & PORT_CONTROL != 0;
        if input == output || audio == control {
            continue;
        }
        let (port_type, symbol) = match (audio, input) {
            (true, true) => {
                ai += 1;
                (PluginPortType::AudioInput, format!("audio_in_{}", ai - 1))
            }
            (true, false) => {
                ao += 1;
                (PluginPortType::AudioOutput, format!("audio_out_{}", ao - 1))
            }
            (false, true) => {
                ci += 1;
                (PluginPortType::ControlInput, format!("port_{i}"))
            }
            (false, false) => {
                co += 1;
                (PluginPortType::ControlOutput, format!("port_{i}"))
            }
        };
        let meta = unsafe { port_meta(desc, i, control) };
        ports.push(PluginPortInfo {
            index: i,
            symbol,
            name: port_name,
            port_type,
            default_value: meta.default,
            min_value: meta.min,
            max_value: meta.max,
            is_toggle: meta.toggled,
            step_count: meta.steps,
            is_logarithmic: meta.logarithmic,
        });
    }
    DescribedPorts {
        ports,
        audio_inputs: ai,
        audio_outputs: ao,
        control_inputs: ci,
        control_outputs: co,
    }
}

unsafe fn port_meta(desc: &Descriptor, index: usize, control: bool) -> ControlMeta {
    if control {
        control_meta(unsafe { *desc.port_range_hints.add(index) }, SCAN_RATE)
    } else {
        ControlMeta { min: -1.0, max: 1.0, default: 0.0, toggled: false, logarithmic: false, steps: 0 }
    }
}

fn category_for(name: &str, ai: usize, ao: usize) -> PluginCategory {
    if ai == 0 && ao > 0 {
        PluginCategory::Generator
    } else if ao == 0 && ai > 0 {
        PluginCategory::Analyser
    } else {
        PluginCategory::from_class_label(name)
    }
}
