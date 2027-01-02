use serde_json::Value;
use zestbay_ctl::Request;

mod app;
mod ext;
mod graph;
mod plugins;
mod rules;
mod volume;

fn s(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(text) => text.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

fn b(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}

fn f(v: &Value, key: &str) -> Option<f64> {
    v[key].as_f64()
}

fn pct(level: f64) -> String {
    format!("{:.0}%", level * 100.0)
}

fn duration(v: &Value, key: &str) -> String {
    let samples = f(v, key).unwrap_or(0.0);
    match f(v, "rate") {
        Some(rate) if rate > 0.0 => format!("{samples:.0} samples ({:.1} ms)", samples * 1000.0 / rate),
        _ => format!("{samples:.0} samples"),
    }
}

fn num(x: f64) -> String {
    let text = format!("{x:.3}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0".into() } else { text.to_string() }
}

fn port_text(v: &Value) -> String {
    format!("{}:{}", s(v, "node"), s(v, "port"))
}

fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

pub(crate) fn print_human(request: &Request, data: &Value) {
    match request {
        Request::Ping => app::version(data),
        Request::Status => app::status(data),
        Request::Nodes => graph::nodes(data),
        Request::Node { .. } => graph::node(data),
        Request::Links => graph::links(data),
        Request::Connect { .. } => graph::connected(data),
        Request::Disconnect { .. } => graph::disconnected(data),
        Request::Volume { .. } | Request::Master { .. } | Request::MasterMute { .. } => volume::level(data),
        Request::MasterTarget { .. } => volume::master_target(data),
        Request::Tempo { .. } => app::tempo(data),
        Request::PluginVolume { .. } => volume::plugin_volume(data),
        Request::Tray { node: None, .. } => volume::tray_list(data),
        Request::Tray { .. } => volume::tray_node(data),
        Request::Mute { .. } => volume::mute(data),
        Request::Default { .. } => graph::default_node(data),
        Request::Plugins => plugins::list(data),
        Request::Catalog { .. } => plugins::catalog(data),
        Request::Rescan => println!("Rescanning plugins"),
        Request::PluginShow { .. } => plugins::show(data),
        Request::PluginAdd { .. } => plugins::added(data),
        Request::PluginRemove { .. } => plugins::removed(data),
        Request::PluginState { .. } => plugins::state(data),
        Request::PluginUi { .. } => plugins::ui_opened(data),
        Request::PluginLearn { plugin: None, .. } => println!("No longer waiting for a MIDI controller"),
        Request::PluginLearn { .. } => plugins::learning(data),
        Request::Params { .. } => plugins::print_params(data),
        Request::Param { .. } => plugins::param(data),
        Request::Presets { .. } => plugins::presets(data),
        Request::PresetLoad { .. } => plugins::preset_loaded(data),
        Request::PresetSave { .. } => plugins::preset_saved(data),
        Request::Rules => rules::list(data),
        Request::RulesSet { .. } => rules::switched(data),
        Request::Exclusive { .. } => rules::exclusive(data),
        Request::RulesApply => println!("Applied the rules"),
        Request::RulesSnapshot => rules::snapshot(data),
        Request::RuleSet { .. } => rules::rule_switched(data),
        Request::RuleRemove { .. } => rules::rule_removed(data),
        Request::Sessions => app::sessions(data),
        Request::SessionSwitch { .. } => app::session_switching(data),
        Request::SessionCreate { .. } => app::session_created(data),
        Request::SessionRename { .. } => app::session_renamed(data),
        Request::SessionDuplicate { .. } => app::session_duplicated(data),
        Request::SessionDelete { .. } => app::session_deleted(data),
        Request::Subgraphs => graph::subgraphs(data),
        Request::SubgraphBypass { .. } => graph::subgraph_bypass(data),
        Request::SubgraphOff { .. } => graph::subgraph_off(data),
        Request::Vdevs => graph::vdevs(data),
        Request::VdevAdd { .. } | Request::VdevSet { .. } => graph::vdev(data),
        Request::VdevRemove { .. } => graph::vdev_removed(data),
        Request::Window { .. } => app::window(data),
        Request::Quit => println!("ZestBay is quitting"),
        Request::Restart => println!("ZestBay is restarting"),
        Request::Subscribe { .. } => println!("Watching for changes"),
        Request::Hello { .. }
        | Request::ExtensionMenu { .. }
        | Request::ExtensionNodeMenu { .. }
        | Request::ExtensionActions { .. }
        | Request::ExtensionCards { .. } => println!("OK"),
        Request::Extensions => ext::list(data),
        Request::ExtensionSet { .. } => ext::switched(data),
        Request::ExtensionRestart { .. } => ext::restarted(data),
        Request::ExtensionRun { .. } => ext::ran(data),
        Request::ExtensionMarket { .. } => ext::market(data),
        Request::ExtensionInstall { .. } => ext::installed(data),
        Request::ExtensionUninstall { .. } => println!("Uninstalled {}", s(data, "uninstalled")),
        Request::Notify { .. } => println!("Notification shown"),
    }
}

pub(crate) use ext::event as print_event;

pub(crate) fn empty_note(request: &Request, data: &Value) -> Option<&'static str> {
    let empty = |v: &Value| v.as_array().is_some_and(|a| a.is_empty());
    match request {
        Request::Nodes if empty(data) => Some("No nodes"),
        Request::Links if empty(data) => Some("No links"),
        Request::Plugins if empty(data) => Some("No plugins loaded"),
        Request::Catalog { .. } if empty(&data["plugins"]) => Some("No plugins match"),
        Request::Subgraphs if empty(data) => Some("No subgraphs"),
        Request::Vdevs if empty(data) => Some("No virtual devices"),
        Request::Extensions if empty(data) => Some("No extensions installed"),
        Request::ExtensionMarket { .. } if empty(&data["entries"]) => Some("No extensions match"),
        Request::Tray { node: None, .. } if empty(&data["nodes"]) => Some("No volume icons in the tray"),
        Request::Presets { .. } if empty(&data["presets"]) => Some("No presets"),
        Request::Params { .. } if empty(&data["params"]) && empty(&data["outputs"]) => Some("No parameters"),
        Request::Sessions if empty(&data["sessions"]) && !data["current"].is_null() => Some("No sessions"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_print_compactly() {
        assert_eq!(num(3.0), "3");
        assert_eq!(num(-0.0001), "0");
        assert_eq!(num(0.125), "0.125");
        assert_eq!(pct(0.554), "55%");
    }
}
