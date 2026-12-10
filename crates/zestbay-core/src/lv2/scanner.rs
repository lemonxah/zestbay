use lilv::World;
use lilv::node::Node;

use super::types::*;

mod ports;

pub use ports::{Lv2PortClassification, classify_lv2_ports};

const PROVIDED_FEATURES: &[&str] = &[
    "http://lv2plug.in/ns/ext/urid#map",
    "http://lv2plug.in/ns/ext/urid#unmap",
    "http://lv2plug.in/ns/ext/worker#schedule",
    "http://lv2plug.in/ns/ext/log#log",
    "http://lv2plug.in/ns/ext/options#options",
    "http://lv2plug.in/ns/ext/buf-size#boundedBlockLength",
    "http://lv2plug.in/ns/ext/state#interface",
    "http://lv2plug.in/ns/ext/state#makePath",
    "http://lv2plug.in/ns/ext/state#freePath",
    "http://lv2plug.in/ns/ext/state#mapPath",
    "http://lv2plug.in/ns/ext/data-access",
    "http://lv2plug.in/ns/ext/instance-access",
    "http://lv2plug.in/ns/ext/resize-port#resize",
    "http://lv2plug.in/ns/ext/uri-map",
    "http://lv2plug.in/ns/lv2core#hardRTCapable",
    "http://lv2plug.in/ns/lv2core#isLive",
    "http://lv2plug.in/ns/lv2core#inPlaceBroken",
];

pub fn resolve_control_default(default: f32, min: f32, max: f32) -> f32 {
    if default.is_finite() {
        return default;
    }
    let mut value = 0.0f32;
    if min.is_finite() {
        value = value.max(min);
    }
    if max.is_finite() {
        value = value.min(max);
    }
    value
}

pub fn scan_plugins() -> Vec<Lv2PluginInfo> {
    let world = crate::lv2::load_world();
    scan_plugins_with_world(&world)
}

struct ScanNodes {
    ui_classes: [Node; 7],
    replaces: [Node; 2],
}

impl ScanNodes {
    fn new(world: &World) -> Self {
        Self {
            ui_classes: [
                world.new_uri("http://lv2plug.in/ns/extensions/ui#Gtk3UI"),
                world.new_uri("http://lv2plug.in/ns/extensions/ui#X11UI"),
                world.new_uri("http://lv2plug.in/ns/extensions/ui#Qt5UI"),
                world.new_uri("http://lv2plug.in/ns/extensions/ui#GtkUI"),
                world.new_uri("http://lv2plug.in/ns/extensions/ui#Gtk4UI"),
                world.new_uri("http://kxstudio.sf.net/ns/lv2ext/external-ui#Widget"),
                world.new_uri("http://lv2plug.in/ns/extensions/ui#external"),
            ],
            replaces: [
                world.new_uri("http://purl.org/dc/terms/replaces"),
                world.new_uri("http://purl.org/dc/elements/1.1/replaces"),
            ],
        }
    }

    fn has_ui(&self, plugin: &lilv::plugin::Plugin) -> bool {
        plugin
            .uis()
            .map(|uis| {
                uis.iter()
                    .any(|ui| self.ui_classes.iter().any(|cls| ui.is_a(cls)))
            })
            .unwrap_or(false)
    }

    fn ladspa_ids(&self, plugin: &lilv::plugin::Plugin) -> Vec<u64> {
        let mut ladspa_ids: Vec<u64> = Vec::new();
        for predicate in &self.replaces {
            for node in plugin.value(predicate).iter() {
                if let Some(id) = node.as_uri().and_then(parse_ladspa_urn)
                    && !ladspa_ids.contains(&id)
                {
                    ladspa_ids.push(id);
                }
            }
        }
        ladspa_ids
    }
}

pub fn scan_plugins_with_world(world: &World) -> Vec<Lv2PluginInfo> {
    let nodes = ScanNodes::new(world);
    let mut plugins = Vec::new();

    for plugin in world.plugins().iter() {
        if let Some(info) = describe_plugin(world, &plugin, &nodes) {
            plugins.push(info);
        }
    }

    plugins.sort_by_key(|p| p.name.to_lowercase());
    plugins
}

fn describe_plugin(
    world: &World,
    plugin: &lilv::plugin::Plugin,
    nodes: &ScanNodes,
) -> Option<Lv2PluginInfo> {
    if !plugin.verify() {
        return None;
    }

    let uri = plugin.uri().as_uri()?.to_string();
    let name = plugin.name().as_str()?.to_string();

    let category =
        Lv2PluginCategory::from_class_label(plugin.class().label().as_str().unwrap_or("Plugin"));

    let author = plugin
        .author_name()
        .and_then(|n| n.as_str().map(String::from));

    let classification = classify_lv2_ports(world, plugin)?;

    let required_features: Vec<String> = plugin
        .required_features()
        .iter()
        .filter_map(|n| n.as_uri().map(String::from))
        .collect();

    let compatible = required_features
        .iter()
        .all(|req| PROVIDED_FEATURES.iter().any(|provided| provided == req));

    let has_ui = nodes.has_ui(plugin);
    let ladspa_ids = nodes.ladspa_ids(plugin);

    Some(Lv2PluginInfo {
        uri,
        name,
        category,
        author,
        ports: classification.ports,
        audio_inputs: classification.audio_inputs,
        audio_outputs: classification.audio_outputs,
        control_inputs: classification.control_inputs,
        control_outputs: classification.control_outputs,
        required_features,
        compatible,
        has_ui,
        format: PluginFormat::Lv2,
        library_path: String::new(),
        ladspa_ids,
    })
}

fn parse_ladspa_urn(uri: &str) -> Option<u64> {
    uri.strip_prefix("urn:ladspa:")?
        .parse::<u64>()
        .ok()
        .filter(|id| *id != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ladspa_urn_gives_the_unique_id() {
        assert_eq!(parse_ladspa_urn("urn:ladspa:5002173"), Some(5002173));
        assert_eq!(parse_ladspa_urn("urn:ladspa:0"), None);
        assert_eq!(parse_ladspa_urn("urn:ladspa:abc"), None);
        assert_eq!(parse_ladspa_urn("http://example.org/plugin"), None);
    }

    #[test]
    fn default_kept_when_finite() {
        assert_eq!(resolve_control_default(0.5, 0.0, 1.0), 0.5);
    }

    #[test]
    fn nan_default_falls_back_to_zero_in_range() {
        assert_eq!(resolve_control_default(f32::NAN, -1.0, 1.0), 0.0);
        assert_eq!(resolve_control_default(f32::NAN, 20.0, 20000.0), 20.0);
        assert_eq!(resolve_control_default(f32::NAN, -60.0, -6.0), -6.0);
    }

    #[test]
    fn nan_default_with_partial_bounds() {
        assert_eq!(resolve_control_default(f32::NAN, f32::NAN, f32::NAN), 0.0);
        assert_eq!(resolve_control_default(f32::NAN, 5.0, f32::NAN), 5.0);
        assert_eq!(resolve_control_default(f32::NAN, f32::NAN, -3.0), -3.0);
    }

    #[test]
    fn fixed_block_length_not_provided() {
        assert!(!PROVIDED_FEATURES.contains(&"http://lv2plug.in/ns/ext/buf-size#fixedBlockLength"));
        assert!(
            !PROVIDED_FEATURES.contains(&"http://lv2plug.in/ns/ext/buf-size#powerOf2BlockLength")
        );
    }
}
