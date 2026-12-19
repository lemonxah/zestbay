use iced::Task;
use serde::Deserialize;

use super::dialogs::Dialog;
use super::{Focus, MenuKind, Msg, State};
use crate::gui::graph::history::HistoryEntry;
use crate::gui::graph::types::NodeData;
use crate::gui::graph::GraphView;
use crate::gui::screen::Cx;
use crate::gui::theme::hex_color;
use crate::gui::widgets::{MenuEntry, MenuItem};

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct ExtensionItem {
    pub ext: String,
    pub id: String,
    pub label: String,
    pub nodes: Vec<String>,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrayStyle {
    pub key: String,
    pub label: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrayColor {
    pub key: String,
    pub label: String,
    pub hex: String,
}

#[derive(Debug, Clone, Default, Deserialize, PartialEq)]
#[serde(default)]
pub struct TrayOptions {
    pub styles: Vec<TrayStyle>,
    pub colors: Vec<TrayColor>,
}

#[derive(Debug, Clone)]
pub enum Act {
    OpenSubgraph,
    EditSubgraph,
    SubgraphBypass,
    SubgraphOff,
    Duplicate,
    SaveTemplate,
    UnsnapHost,
    RemoveHostMeters,
    MeterPorts(bool),
    HwHidden,
    TrayVolume,
    TrayStyle(String),
    TrayColor(String),
    TrayLetter(String),
    MasterVolume,
    VolumeParam,
    Hide,
    Pin,
    ConnectedOnly,
    Colour(String),
    ToggleDefault,
    GroupNode,
    Rename,
    SnapMeter(&'static str),
    UnsnapMeter,
    OpenUi,
    RemovePlugin,
    Ungroup,
    DeleteSubgraph,
    EditVdev,
    RemoveVdev,
    Extension(String, String),
    RenamePort,
    DisconnectPort,
    DisconnectLinks,
    BlockLinks,
    RemoveBlock(String),
    Undo,
    Redo,
    SelectAll,
    DeleteSelectedLinks,
    BlockSelectedLinks,
    AddPlugin,
    DeviceProfiles(u32),
    AddMeter(i32),
    UnsnapAll,
    GroupSelected,
    NewSubgraph,
    AddVdev,
    UnhideAll,
    Fit,
    ResetZoom,
    AutoLayout(bool),
    Profile(i32),
    ResetDevice,
    ApplyPreset(String),
    NewPreset,
    SetDefaultPreset,
    ClearDefaultPreset,
    DeletePreset,
    Nothing,
}

impl Act {
    pub fn is_toggle(&self) -> bool {
        matches!(self, Act::TrayVolume | Act::MasterVolume | Act::ConnectedOnly)
    }
}

const COLOURS: [(&str, &str); 8] = [
    ("Hardware", "catHardware"),
    ("Virtual", "catVirtual"),
    ("Subgraph", "catSubgraph"),
    ("Accent", "accent"),
    ("App", "catApp"),
    ("Plugin", "catPlugin"),
    ("MIDI", "catMidi"),
    ("Destructive", "textDestructive"),
];

pub const METER_CHOICES: [(&str, i32); 7] = [
    ("1 channel (mono)", 1),
    ("2 channels (stereo)", 2),
    ("3 channels", 3),
    ("4 channels", 4),
    ("5 channels", 5),
    ("6 channels", 6),
    ("8 channels (7.1)", 8),
];

fn item(label: impl Into<String>, act: Act) -> MenuItem<Msg> {
    MenuItem::new(label).on(Msg::Menu(act))
}

pub fn extension_kind(graph: &GraphView) -> &'static str {
    let Some(n) = graph.context_node.as_ref() else {
        return "";
    };
    if graph.context_is_meter() {
        return "";
    }
    if graph.context_is_subgraph() {
        return "subgraph";
    }
    if graph.context_is_vdev() {
        return "virtual";
    }
    if graph.context_is_plugin() {
        return "plugin";
    }
    if n.kind == "StreamOutput" || n.kind == "StreamInput" { "app" } else { "device" }
}

pub fn shown_extensions<'a>(items: &'a [ExtensionItem], kind: &str) -> Vec<&'a ExtensionItem> {
    items.iter().filter(|i| !kind.is_empty() && i.nodes.iter().any(|k| k == kind)).collect()
}

pub fn count_label(base: &str, count: usize) -> String {
    if count > 0 { format!("{base} ({count})") } else { base.to_string() }
}

pub fn many_label(n: usize, many: impl Fn(usize) -> String, one: &str) -> String {
    if n > 1 { many(n) } else { one.to_string() }
}

pub fn preset_changes_label(changes: &[String]) -> String {
    let first = changes.first().map(|c| c.split(": ").next().unwrap_or_default().to_string()).unwrap_or_default();
    let more = if changes.len() > 1 { format!("  (+{} more)", changes.len() - 1) } else { String::new() };
    format!("Changed: {first}{more}")
}

fn tray_color(n: &NodeData) -> String {
    n.extra.get("trayColor").and_then(|v| v.as_str()).unwrap_or_default().to_string()
}

fn live_node(graph: &GraphView) -> Option<&NodeData> {
    graph.context_node.as_ref().and_then(|n| graph.find_node_data(n.id))
}

fn tray_menu(state: &State, graph: &GraphView) -> Option<MenuEntry<Msg>> {
    let live = live_node(graph);
    let in_tray = live.is_some_and(|n| n.tray_volume == Some(true));
    if !(in_tray && !graph.context_is_meter() && state.tray_available) {
        return None;
    }
    let live = live?;
    let letter = live.tray_letter.clone().unwrap_or_default();
    let color = tray_color(live);
    let style_set = live.tray_style_set == Some(true);
    let mut styles = vec![
        item("Automatic", Act::TrayStyle(String::new())).selected(!style_set).entry(),
        MenuEntry::Separator,
    ];
    for s in &state.tray.styles {
        styles.push(
            item(s.label.clone(), Act::TrayStyle(s.key.clone()))
                .selected(style_set && live.tray_style.as_deref() == Some(s.key.as_str()))
                .entry(),
        );
    }
    let mut colours: Vec<MenuEntry<Msg>> = state
        .tray
        .colors
        .iter()
        .map(|t| {
            item(t.label.clone(), Act::TrayColor(t.key.clone()))
                .swatch(hex_color(&t.hex))
                .selected(color == t.key)
                .entry()
        })
        .collect();
    if color.starts_with('#') {
        colours.push(item(format!("Custom ({color})"), Act::Nothing).swatch(hex_color(&color)).selected(true).entry());
    }
    let mut entries = vec![
        MenuItem::new("Style").submenu(styles).entry(),
        MenuItem::new("Colour").submenu(colours).entry(),
        MenuEntry::Separator,
        item("No letter", Act::TrayLetter(String::new())).selected(letter.is_empty()).entry(),
        item("First letter of the name", Act::TrayLetter("auto".into())).selected(letter == "auto").entry(),
    ];
    if letter.chars().count() == 1 {
        entries.push(item(format!("Letter {letter}"), Act::Nothing).selected(true).entry());
    }
    Some(MenuItem::new("Tray icon").submenu(entries).entry())
}

fn colour_menu(graph: &GraphView) -> MenuEntry<Msg> {
    let node = graph.context_node.as_ref();
    let enabled = node.is_some_and(|n| !n.key().is_empty());
    let current = node
        .and_then(|n| graph.node_style(n))
        .and_then(|s| s.get("color"))
        .and_then(|v| v.as_str())
        .unwrap_or_default()
        .to_string();
    let mut entries = vec![item("Default", Act::Colour(String::new())).selected(current.is_empty()).entry(), MenuEntry::Separator];
    for (label, token) in COLOURS {
        let mut it = item(label, Act::Colour(token.into())).selected(current == token);
        if let Some(col) = graph.colors.token(token) {
            it = it.swatch(col);
        }
        entries.push(it.entry());
    }
    MenuItem::new("Colour").submenu(entries).enabled(enabled).entry()
}

fn node_entries(state: &State, graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let mut e = Vec::new();
    let node = graph.context_node.as_ref();
    let is_sg = graph.context_is_subgraph();
    let is_vdev = graph.context_is_vdev();
    let is_plugin = graph.context_is_plugin();
    let is_meter = graph.context_is_meter();
    if is_sg {
        let n = node.cloned().unwrap_or_default();
        e.push(item("Open subgraph", Act::OpenSubgraph).entry());
        e.push(item("Edit subgraph\u{2026}", Act::EditSubgraph).entry());
        e.push(
            item(if n.bypassed == Some(true) { "Stop bypassing" } else { "Bypass subgraph" }, Act::SubgraphBypass).entry(),
        );
        e.push(
            item(if n.off == Some(true) { "Switch subgraph on" } else { "Switch subgraph off" }, Act::SubgraphOff).entry(),
        );
        e.push(item("Duplicate", Act::Duplicate).entry());
        e.push(item("Save as template\u{2026}", Act::SaveTemplate).entry());
        e.push(MenuEntry::Separator);
    }
    let snapped = node.map(|n| graph.meters_snapped_on(n.id).len()).unwrap_or(0);
    if snapped > 0 {
        e.push(item(many_label(snapped, |n| format!("Unsnap {n} meters"), "Unsnap meter"), Act::UnsnapHost).entry());
        e.push(
            item(many_label(snapped, |n| format!("Remove {n} snapped meters"), "Remove snapped meter"), Act::RemoveHostMeters)
                .destructive()
                .entry(),
        );
    }
    if let Some(n) = node {
        if graph.can_meter_ports(n, false) {
            let count = graph.audio_ports_of(n.id, false).len();
            e.push(item(count_label("Meter inputs", count), Act::MeterPorts(false)).entry());
        }
        if graph.can_meter_ports(n, true) {
            let count = graph.audio_ports_of(n.id, true).len();
            e.push(item(count_label("Meter outputs", count), Act::MeterPorts(true)).entry());
        }
        let hw_shown = n.hw_volume.is_some();
        let hw_hidden = n.hw_hidden == Some(true);
        if hw_shown || hw_hidden {
            e.push(
                item(if hw_hidden { "Show hardware volume" } else { "Hide hardware volume" }, Act::HwHidden).entry(),
            );
        }
    }
    let live = live_node(graph);
    let has_volume = live.is_some_and(|n| n.volume.is_some());
    if has_volume && !is_meter && state.tray_available {
        e.push(item("Volume icon in tray", Act::TrayVolume).toggle(live.is_some_and(|n| n.tray_volume == Some(true))).entry());
    }
    if let Some(tray) = tray_menu(state, graph) {
        e.push(tray);
    }
    if has_volume && !is_meter {
        e.push(item("Master volume", Act::MasterVolume).toggle(live.is_some_and(|n| n.master_volume == Some(true))).entry());
    }
    if is_plugin && !is_meter {
        let label = match node.and_then(|n| n.volume_param.as_deref()).filter(|p| !p.is_empty()) {
            Some(p) => format!("Volume: {p}\u{2026}"),
            None => "Choose volume parameter\u{2026}".to_string(),
        };
        e.push(item(label, Act::VolumeParam).entry());
    }
    e.push(item("Hide", Act::Hide).entry());
    let pinned = node.is_some_and(|n| !n.key().is_empty() && graph.pinned_nodes.contains(n.key()));
    e.push(item(if pinned { "Unpin" } else { "Pin" }, Act::Pin).entry());
    if node.is_some_and(|n| !n.key().is_empty()) && !is_meter {
        let on = node.is_some_and(|n| graph.is_connected_only(n));
        e.push(item("Connected ports only", Act::ConnectedOnly).toggle(on).entry());
    }
    e.push(colour_menu(graph));
    if graph.context_can_be_default() {
        e.push(MenuEntry::Separator);
        let is_default = node.is_some_and(|n| !graph.default_node_key.is_empty() && n.key() == graph.default_node_key);
        e.push(item(if is_default { "Clear default" } else { "Set as default" }, Act::ToggleDefault).entry());
    }
    if is_plugin {
        e.push(MenuEntry::Separator);
        e.push(item("Group into subgraph\u{2026}", Act::GroupNode).entry());
        e.push(item("Rename\u{2026}", Act::Rename).entry());
    }
    if is_meter {
        let n = node.cloned().unwrap_or_default();
        e.push(item("Snap to source port", Act::SnapMeter("source")).enabled(graph.can_snap_meter(&n, "source")).entry());
        e.push(item("Snap to destination port", Act::SnapMeter("dest")).enabled(graph.can_snap_meter(&n, "dest")).entry());
        let side = graph.docked_meters.get(n.key()).filter(|_| !n.key().is_empty()).cloned().unwrap_or_default();
        if !side.is_empty() {
            e.push(item("Unsnap meter", Act::UnsnapMeter).entry());
        }
    }
    if is_plugin && !is_meter {
        let has_ui = node.is_some_and(|n| n.plugin_has_ui != Some(false));
        e.push(item("Open UI\u{2026}", Act::OpenUi).enabled(has_ui).entry());
    }
    if is_plugin {
        e.push(MenuEntry::Separator);
        e.push(item(if is_meter { "Remove meter" } else { "Remove plugin" }, Act::RemovePlugin).destructive().entry());
    }
    if is_sg || is_vdev {
        e.push(MenuEntry::Separator);
    }
    if is_sg {
        e.push(item("Ungroup", Act::Ungroup).entry());
        e.push(item("Delete subgraph", Act::DeleteSubgraph).destructive().entry());
    }
    if is_vdev {
        e.push(item("Edit virtual device\u{2026}", Act::EditVdev).entry());
        e.push(item("Remove virtual device", Act::RemoveVdev).destructive().entry());
    }
    let shown = shown_extensions(&state.extension_items, extension_kind(graph));
    if !shown.is_empty() {
        e.push(MenuEntry::Separator);
        let items = shown
            .iter()
            .map(|i| item(i.label.clone(), Act::Extension(i.ext.clone(), i.id.clone())).entry())
            .collect();
        e.push(MenuItem::new("Extensions").submenu(items).entry());
    }
    e
}

fn port_entries(graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let mut e = Vec::new();
    if graph.context_is_plugin() {
        e.push(item("Rename port\u{2026}", Act::RenamePort).entry());
    }
    let attached = graph.context_port_id.map(|p| graph.visible_links_of_port(p)).unwrap_or_default();
    e.push(
        item(many_label(attached.len(), |n| format!("Disconnect {n} links"), "Disconnect"), Act::DisconnectPort)
            .enabled(!attached.is_empty())
            .entry(),
    );
    e
}

fn link_entries(graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let n = graph.context_link_ids.len();
    vec![
        item(many_label(n, |n| format!("Disconnect {n} links"), "Disconnect"), Act::DisconnectLinks).hint("Del").entry(),
        item(many_label(n, |n| format!("Block {n} connections"), "Block this connection"), Act::BlockLinks)
            .destructive()
            .entry(),
    ]
}

fn block_entries(graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let block = graph.context_block.as_ref();
    let label = block.map(|b| format!("Blocked: {}", b.pair.label)).unwrap_or_default();
    let rule = block.map(|b| b.pair.rule_id.clone()).unwrap_or_default();
    vec![
        MenuItem::new(label).enabled(false).entry(),
        MenuEntry::Separator,
        item("Remove block", Act::RemoveBlock(rule)).entry(),
    ]
}

fn canvas_entries(graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let mut e = Vec::new();
    let undo = graph.undo_stack.last().map(|h| format!("Undo {}", h.label())).unwrap_or_else(|| "Undo".into());
    let redo = graph.redo_stack.last().map(|h| format!("Redo {}", h.label())).unwrap_or_else(|| "Redo".into());
    e.push(item(undo, Act::Undo).hint("Ctrl+Z").enabled(graph.can_undo()).entry());
    e.push(item(redo, Act::Redo).hint("Ctrl+Shift+Z").enabled(graph.can_redo()).entry());
    e.push(MenuEntry::Separator);
    e.push(item("Select all", Act::SelectAll).hint("Ctrl+A").entry());
    let any_links = !graph.selected_links.is_empty();
    e.push(item("Delete selected links", Act::DeleteSelectedLinks).enabled(any_links).entry());
    e.push(item("Block selected links", Act::BlockSelectedLinks).destructive().enabled(any_links).entry());
    e.push(MenuEntry::Separator);
    e.push(item("Add plugin\u{2026}", Act::AddPlugin).entry());
    let devices: Vec<MenuEntry<Msg>> = graph
        .audio_devices
        .iter()
        .map(|d| item(format!("{}\u{2026}", d.name), Act::DeviceProfiles(d.id)).entry())
        .collect();
    let has_devices = !devices.is_empty();
    e.push(MenuItem::new("Audio devices").submenu(devices).enabled(has_devices).entry());
    let meters = METER_CHOICES.iter().map(|(label, n)| item(*label, Act::AddMeter(*n)).entry()).collect();
    e.push(MenuItem::new("Add meter").submenu(meters).entry());
    let snapped = graph.snapped_meter_count();
    if snapped > 0 {
        e.push(item(many_label(snapped, |n| format!("Unsnap all {n} meters"), "Unsnap meter"), Act::UnsnapAll).entry());
    }
    e.push(item("Group into subgraph\u{2026}", Act::GroupSelected).enabled(!graph.selected_plugin_ids().is_empty()).entry());
    e.push(item("New empty subgraph\u{2026}", Act::NewSubgraph).entry());
    if graph.current_subgraph.is_empty() {
        e.push(item("Add virtual device\u{2026}", Act::AddVdev).entry());
    }
    e.push(MenuEntry::Separator);
    e.push(item("Unhide all", Act::UnhideAll).enabled(!graph.hidden_nodes.is_empty()).entry());
    e.push(item("Fit to view", Act::Fit).hint("Home").entry());
    e.push(item("Reset zoom", Act::ResetZoom).entry());
    e.push(item("Auto layout", Act::AutoLayout(false)).hint("L").entry());
    e.push(item("Auto layout, including pinned", Act::AutoLayout(true)).hint("Shift+L").entry());
    e
}

pub fn can_reset_device(graph: &GraphView) -> bool {
    let cur = graph.profile_menu_current;
    let p = &graph.profile_menu_profiles;
    cur >= 0 && p.iter().any(|x| x.name == "off") && p.iter().any(|x| x.index == cur && x.name != "off")
}

fn profile_entries(graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let mut e = vec![MenuItem::new(graph.profile_menu_name.clone()).enabled(false).entry(), MenuEntry::Separator];
    for p in &graph.profile_menu_profiles {
        e.push(
            item(p.description.clone(), Act::Profile(p.index))
                .selected(p.index == graph.profile_menu_current)
                .enabled(p.available)
                .entry(),
        );
    }
    e.push(MenuEntry::Separator);
    e.push(item("Reset device (off and back on)", Act::ResetDevice).enabled(can_reset_device(graph)).entry());
    e
}

pub fn preset_label(name: &str, default: &str) -> String {
    if name == default { format!("\u{2605} {name}") } else { name.to_string() }
}

fn preset_entries(graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    let sel = &graph.preset_menu_selected;
    let def = &graph.preset_menu_default;
    let mut e: Vec<MenuEntry<Msg>> = graph
        .preset_menu_names
        .iter()
        .map(|n| item(preset_label(n, def), Act::ApplyPreset(n.clone())).selected(n == sel).entry())
        .collect();
    if graph.preset_menu_names.is_empty() {
        e.push(MenuItem::new("No presets saved yet").enabled(false).entry());
    }
    e.push(MenuEntry::Separator);
    e.push(item("New preset (reset to defaults)", Act::NewPreset).entry());
    e.push(MenuEntry::Separator);
    if !graph.preset_menu_changes.is_empty() {
        e.push(MenuItem::new(preset_changes_label(&graph.preset_menu_changes)).enabled(false).entry());
    }
    e.push(
        item(format!("Set \u{201c}{sel}\u{201d} as default"), Act::SetDefaultPreset)
            .enabled(!sel.is_empty() && sel != def)
            .entry(),
    );
    e.push(item("Clear default", Act::ClearDefaultPreset).enabled(!def.is_empty()).entry());
    e.push(
        item(format!("Delete \u{201c}{sel}\u{201d}"), Act::DeletePreset)
            .destructive()
            .enabled(!sel.is_empty())
            .entry(),
    );
    e
}

pub(super) fn entries(state: &State, kind: MenuKind, graph: &GraphView) -> Vec<MenuEntry<Msg>> {
    match kind {
        MenuKind::Node => node_entries(state, graph),
        MenuKind::Port => port_entries(graph),
        MenuKind::Link => link_entries(graph),
        MenuKind::Block => block_entries(graph),
        MenuKind::Canvas => canvas_entries(graph),
        MenuKind::Profile => profile_entries(graph),
        MenuKind::Preset => preset_entries(graph),
    }
}

fn open_text_dialog(state: &mut State, dialog: Dialog, graph: &mut GraphView) -> Task<Msg> {
    state.open_dialog(dialog, graph);
    super::focus_task(Focus::FieldSelectAll)
}

pub(super) fn apply(state: &mut State, act: Act, graph: &mut GraphView, cx: &mut Cx) -> Task<Msg> {
    let node = graph.context_node.clone();
    let node_id = graph.context_node_id;
    let sg_id = node.as_ref().and_then(|n| n.subgraph_id.clone()).unwrap_or_default();
    let vdev_id = node.as_ref().and_then(|n| n.vdev_id.clone()).unwrap_or_default();
    let live = live_node(graph).cloned();
    match act {
        Act::OpenSubgraph => graph.enter_subgraph(&sg_id, cx),
        Act::EditSubgraph => graph.open_subgraph_editor(&sg_id, cx),
        Act::SubgraphBypass => {
            let on = node.as_ref().is_some_and(|n| n.bypassed == Some(true));
            cx.ctl().set_subgraph_bypass(sg_id, !on);
        }
        Act::SubgraphOff => {
            let on = node.as_ref().is_some_and(|n| n.off == Some(true));
            cx.ctl().set_subgraph_off(sg_id, !on);
        }
        Act::Duplicate => {
            if let Some(n) = &node {
                graph.duplicate_subgraph(n.id, cx);
            }
        }
        Act::SaveTemplate => {
            graph.template_subgraph_id = sg_id;
            let name = node.as_ref().map(|n| n.name.clone()).unwrap_or_default();
            return open_text_dialog(state, Dialog::Template { name }, graph);
        }
        Act::UnsnapHost => {
            if let Some(n) = &node {
                graph.unsnap_meters_on(n.id, cx);
            }
        }
        Act::RemoveHostMeters => {
            if let Some(n) = &node {
                graph.remove_meters_on(n.id, cx);
            }
        }
        Act::MeterPorts(outputs) => {
            if let Some(n) = &node {
                graph.add_meters_to(n, outputs, cx);
            }
        }
        Act::HwHidden => {
            if let Some(n) = &node {
                let hidden = n.hw_hidden == Some(true);
                cx.ctl().set_hw_volume_hidden(n.key().to_string(), !hidden);
            }
        }
        Act::TrayVolume => {
            if let Some(n) = &live {
                cx.ctl().set_tray_volume(n.id, n.tray_volume != Some(true));
            }
        }
        Act::TrayStyle(key) => {
            if let Some(n) = &live {
                cx.ctl().set_tray_icon_style(n.id, key);
            }
        }
        Act::TrayColor(key) => {
            if let Some(n) = &live {
                cx.ctl().set_tray_icon_color(n.id, key);
            }
        }
        Act::TrayLetter(letter) => {
            if let Some(n) = &live {
                cx.ctl().set_tray_icon_letter(n.id, letter);
            }
        }
        Act::MasterVolume => {
            if let Some(n) = &live {
                cx.ctl().set_master_volume(n.id, n.master_volume != Some(true));
            }
        }
        Act::VolumeParam => {
            if let Some(id) = node_id {
                graph.open_plugin_params(id, cx);
            }
        }
        Act::Hide => {
            if let Some(n) = node.as_ref().filter(|n| !n.key().is_empty()) {
                let key = n.key().to_string();
                graph.hidden_nodes.insert(key.clone());
                graph.persist_hidden(cx);
                graph.push_undo(HistoryEntry::Hide { label: "hide 1 node".into(), keys: vec![key] });
                graph.request_paint();
            }
        }
        Act::Pin => {
            if let Some(n) = &node {
                graph.toggle_pinned(n, cx);
            }
        }
        Act::ConnectedOnly => {
            if let Some(n) = &node {
                let on = graph.is_connected_only(n);
                graph.set_node_style(n, "connectedOnly", serde_json::Value::Bool(!on), cx);
            }
        }
        Act::Colour(token) => {
            if let Some(n) = &node {
                graph.set_node_style(n, "color", serde_json::Value::String(token), cx);
            }
        }
        Act::ToggleDefault => {
            if let Some(n) = &node {
                let key = n.key().to_string();
                if key == graph.default_node_key && !graph.default_node_key.is_empty() {
                    graph.default_node_key.clear();
                    cx.ctl().set_default_node(String::new());
                } else if !key.is_empty() {
                    graph.default_node_key = key.clone();
                    cx.ctl().set_default_node(key);
                }
                graph.request_paint();
            }
        }
        Act::GroupNode => graph.group_into_subgraph(node_id, cx),
        Act::Rename => {
            let name = node.as_ref().map(|n| n.name.clone()).unwrap_or_default();
            return open_text_dialog(state, Dialog::Rename { node_id, name }, graph);
        }
        Act::SnapMeter(side) => {
            if let Some(n) = &node {
                graph.snap_meter(n, side, cx);
            }
        }
        Act::UnsnapMeter => {
            if let Some(n) = &node {
                let key = n.key().to_string();
                let prev = graph.docked_meters.get(&key).cloned().unwrap_or_default();
                graph.set_meter_snapped(&key, "", cx);
                graph.push_undo(HistoryEntry::Snap {
                    label: "unsnap meter".into(),
                    key,
                    side: String::new(),
                    prev_side: prev,
                });
            }
        }
        Act::OpenUi => {
            if let Some(id) = node_id {
                cx.ctl().open_plugin_ui(id);
            }
        }
        Act::RemovePlugin => {
            if let Some(id) = node_id {
                if let Some(n) = &node {
                    graph.forget_meter_when_gone(n);
                }
                cx.ctl().remove_plugin(id);
            }
        }
        Act::Ungroup => cx.ctl().ungroup_subgraph(sg_id),
        Act::DeleteSubgraph => {
            let n = node.unwrap_or_default();
            state.open_dialog(
                Dialog::DeleteSubgraph {
                    subgraph_id: sg_id,
                    name: n.name.clone(),
                    plugins: n.member_count.unwrap_or(0) as usize,
                    nested: n.nested_count.unwrap_or(0) as usize,
                },
                graph,
            );
        }
        Act::EditVdev => graph.open_vdev_editor(&vdev_id, cx),
        Act::RemoveVdev => cx.ctl().remove_virtual_device(vdev_id),
        Act::Extension(ext, id) => {
            if let Some(n) = &node {
                let payload = serde_json::json!({
                    "id": n.id,
                    "name": n.name,
                    "type": n.kind,
                    "subgraphId": n.subgraph_id.clone().unwrap_or_default(),
                    "vdevId": n.vdev_id.clone().unwrap_or_default(),
                    "kind": extension_kind(graph),
                });
                cx.ctl().run_extension_node_item(ext, id, payload.to_string());
            }
        }
        Act::RenamePort => {
            if let Some(port_id) = graph.context_port_id {
                let name = graph.port_name(port_id);
                return open_text_dialog(state, Dialog::RenamePort { port_id, name }, graph);
            }
        }
        Act::DisconnectPort => {
            let attached = graph.context_port_id.map(|p| graph.visible_links_of_port(p)).unwrap_or_default();
            graph.disconnect_links(&attached, cx);
            graph.request_paint();
        }
        Act::DisconnectLinks => {
            let ids = graph.context_link_ids.clone();
            graph.disconnect_links(&ids, cx);
            graph.selected_links.clear();
            graph.request_paint();
        }
        Act::BlockLinks => {
            let ids = graph.context_link_ids.clone();
            graph.block_links(&ids, cx);
        }
        Act::RemoveBlock(rule) => {
            if !rule.is_empty() {
                cx.ctl().remove_rule(rule);
            }
        }
        Act::Undo => graph.undo(cx),
        Act::Redo => graph.redo(cx),
        Act::SelectAll => graph.select_all(),
        Act::DeleteSelectedLinks => graph.delete_selected_links(cx),
        Act::BlockSelectedLinks => graph.block_selected_links(cx),
        Act::AddPlugin => {
            if let Some(p) = graph.context_canvas_pos {
                graph.pending_plugin_position = Some(p);
            }
            graph.open_plugin_browser(cx);
        }
        Act::DeviceProfiles(device_id) => {
            if graph.prepare_profile_menu(device_id, cx) {
                let at = state.pointer;
                state.open_menu(MenuKind::Profile, at, graph);
            }
        }
        Act::AddMeter(n) => graph.add_meter(n, cx),
        Act::UnsnapAll => graph.unsnap_all_meters(cx),
        Act::GroupSelected => graph.group_into_subgraph(None, cx),
        Act::NewSubgraph => graph.new_empty_subgraph(cx),
        Act::AddVdev => graph.open_vdev_editor("", cx),
        Act::UnhideAll => {
            graph.snap_suspended.clear();
            graph.snap_unanchored_since.clear();
            graph.hidden_nodes.clear();
            graph.persist_hidden(cx);
            graph.request_paint();
        }
        Act::Fit => graph.fit_to_view(),
        Act::ResetZoom => graph.reset_zoom(),
        Act::AutoLayout(all) => graph.request_auto_layout(all, cx),
        Act::Profile(index) => {
            if let (Some(device_id), Some(p)) = (
                graph.profile_menu_device_id,
                graph.profile_menu_profiles.iter().find(|p| p.index == index).cloned(),
            ) {
                graph.select_profile(device_id, &p, cx);
            }
        }
        Act::ResetDevice => {
            if let Some(device_id) = graph.profile_menu_device_id {
                graph.reset_device(device_id, cx);
            }
        }
        Act::ApplyPreset(name) => {
            if let Some(id) = graph.preset_menu_node_id {
                cx.ctl().apply_plugin_preset(id, name);
                graph.preset_changed(cx);
            }
        }
        Act::NewPreset => {
            if let Some(id) = graph.preset_menu_node_id {
                cx.ctl().start_new_plugin_preset(id);
                graph.preset_changed(cx);
            }
        }
        Act::SetDefaultPreset => {
            if let Some(id) = graph.preset_menu_node_id {
                cx.ctl().set_default_plugin_preset(id, graph.preset_menu_selected.clone());
                graph.preset_changed(cx);
            }
        }
        Act::ClearDefaultPreset => {
            if let Some(id) = graph.preset_menu_node_id {
                cx.ctl().set_default_plugin_preset(id, String::new());
                graph.preset_changed(cx);
            }
        }
        Act::DeletePreset => {
            if let Some(id) = graph.preset_menu_node_id {
                cx.ctl().delete_plugin_preset(id, graph.preset_menu_selected.clone());
                graph.preset_changed(cx);
            }
        }
        Act::Nothing => {}
    }
    Task::none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_switch_to_counts_above_one() {
        assert_eq!(many_label(1, |n| format!("Disconnect {n} links"), "Disconnect"), "Disconnect");
        assert_eq!(many_label(3, |n| format!("Disconnect {n} links"), "Disconnect"), "Disconnect 3 links");
        assert_eq!(count_label("Meter inputs", 0), "Meter inputs");
        assert_eq!(count_label("Meter inputs", 2), "Meter inputs (2)");
    }

    #[test]
    fn preset_labels_mark_the_default() {
        assert_eq!(preset_label("Warm", "Warm"), "\u{2605} Warm");
        assert_eq!(preset_label("Warm", ""), "Warm");
        assert_eq!(preset_changes_label(&["Gain: 3 dB".into()]), "Changed: Gain");
        assert_eq!(
            preset_changes_label(&["Gain: 3 dB".into(), "Mix: 50%".into(), "Q: 1".into()]),
            "Changed: Gain  (+2 more)"
        );
    }

    #[test]
    fn extension_items_filter_by_kind() {
        let items = vec![
            ExtensionItem { ext: "a".into(), id: "x".into(), label: "X".into(), nodes: vec!["plugin".into()] },
            ExtensionItem { ext: "b".into(), id: "y".into(), label: "Y".into(), nodes: vec!["app".into(), "device".into()] },
        ];
        assert_eq!(shown_extensions(&items, "plugin").len(), 1);
        assert_eq!(shown_extensions(&items, "device")[0].label, "Y");
        assert!(shown_extensions(&items, "").is_empty());
    }
}
