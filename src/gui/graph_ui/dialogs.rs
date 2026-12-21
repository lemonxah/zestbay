use iced::alignment::Vertical;
use iced::widget::{column, container, row, space, text};
use iced::{Length, Padding, Task};
use crate::gui::Element;

use super::{Msg, State, FIELD_ID};
use crate::gui::backend::desk::Delete;
use crate::gui::graph::history::counted;
use crate::gui::graph::subgraphs::{SubgraphDialogMode, SubgraphDialogRequest};
use crate::gui::graph::GraphView;
use crate::gui::screen::{Cx, Vcx};
use crate::gui::theme::{dim, size, Colors};
use crate::gui::widgets::{self, DialogSpec, MONO, SANS};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stepper {
    Inputs,
    Outputs,
    Channels,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Switch {
    MidiIn,
    MidiOut,
    AsSink,
    AsSource,
}

#[derive(Debug, Clone)]
pub enum DialogMsg {
    Input(String),
    Submit,
    Accept,
    Reject,
    UpdateSelected,
    Step(Stepper, i32),
    Toggle(Switch, bool),
    Kind(usize),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubgraphForm {
    pub create: bool,
    pub node_ids: Vec<u32>,
    pub plugin_count: u32,
    pub nested: bool,
    pub subgraph_id: String,
    pub name: String,
    pub inputs: i32,
    pub outputs: i32,
    pub midi_in: bool,
    pub midi_out: bool,
    pub as_sink: bool,
    pub as_source: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VdevForm {
    pub vdev_id: String,
    pub name: String,
    pub channels: u32,
    pub kind_index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    PresetSave { node_id: u32, selected: String, name: String },
    Template { name: String },
    DeleteSubgraph { subgraph_id: String, name: String, plugins: usize, nested: usize },
    DeleteSelection,
    Rename { node_id: Option<u32>, name: String },
    RenamePort { port_id: u32, name: String },
    Subgraph(SubgraphForm),
    Vdev(VdevForm),
}

fn truthy(v: Option<&serde_json::Value>) -> bool {
    match v {
        None | Some(serde_json::Value::Null) => false,
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Some(serde_json::Value::String(s)) => !s.is_empty(),
        Some(_) => true,
    }
}

fn count_or(v: Option<&serde_json::Value>, fallback: i32) -> i32 {
    match v {
        None => fallback,
        Some(v) => v.as_f64().map(|f| f as i32).unwrap_or(0),
    }
}

impl SubgraphForm {
    pub fn load(req: SubgraphDialogRequest) -> Self {
        let cfg = &req.load;
        let nested = req.nested;
        Self {
            create: req.mode == SubgraphDialogMode::Create,
            node_ids: req.node_ids.clone(),
            plugin_count: req.plugin_count,
            nested,
            subgraph_id: req.subgraph_id.clone(),
            name: cfg.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string(),
            inputs: count_or(cfg.get("inputs"), 2),
            outputs: count_or(cfg.get("outputs"), 2),
            midi_in: truthy(cfg.get("midiIn")),
            midi_out: truthy(cfg.get("midiOut")),
            as_sink: !nested && truthy(cfg.get("asSink")),
            as_source: !nested && truthy(cfg.get("asSource")),
        }
    }

    pub fn can_submit(&self) -> bool {
        !self.name.trim().is_empty() && (self.inputs > 0 || self.outputs > 0 || self.midi_in || self.midi_out)
    }

    pub fn config(&self) -> serde_json::Value {
        serde_json::json!({
            "name": self.name.trim(),
            "inputs": self.inputs,
            "outputs": self.outputs,
            "midiIn": self.midi_in && !self.as_sink,
            "midiOut": self.midi_out && !self.as_source,
            "asSink": self.as_sink,
            "asSource": self.as_source,
        })
    }

    pub fn title(&self) -> &'static str {
        if !self.create {
            "Edit subgraph"
        } else if self.node_ids.is_empty() {
            "New subgraph"
        } else {
            "Group into subgraph"
        }
    }

    pub fn intro(&self) -> String {
        if self.node_ids.is_empty() {
            "Starts empty, with only its inputs and outputs. Open it to add plugins.".to_string()
        } else {
            format!(
                "{}{} move into the subgraph. Wires from outside are rerouted through its inputs and outputs.",
                self.plugin_count,
                if self.plugin_count == 1 { " plugin" } else { " plugins" }
            )
        }
    }

    pub fn device_name(&self) -> String {
        let t = self.name.trim();
        if t.is_empty() { "the subgraph".to_string() } else { t.to_string() }
    }
}

pub fn delete_subgraph_text(name: &str, plugins: usize, nested: usize) -> String {
    let mut parts = Vec::new();
    if plugins > 0 {
        parts.push(counted(plugins, "plugin", "plugins"));
    }
    if nested > 0 {
        parts.push(counted(nested, "nested subgraph", "nested subgraphs"));
    }
    if parts.is_empty() {
        format!("\u{201c}{name}\u{201d} is empty and will be removed.")
    } else {
        format!(
            "\u{201c}{name}\u{201d} and everything inside it will be removed: {}. To keep them, use Ungroup instead.",
            parts.join(" and ")
        )
    }
}

impl Dialog {
    pub fn preset_save(node_id: u32, selected: String) -> Self {
        Dialog::PresetSave { node_id, selected, name: String::new() }
    }

    pub fn subgraph(req: SubgraphDialogRequest) -> Self {
        Dialog::Subgraph(SubgraphForm::load(req))
    }

    pub fn vdev(vdev_id: String, name: String, channels: u32, kind_index: usize) -> Self {
        Dialog::Vdev(VdevForm { vdev_id, name, channels, kind_index })
    }

    fn primary_enabled(&self) -> bool {
        match self {
            Dialog::PresetSave { name, .. } | Dialog::Template { name } => !name.trim().is_empty(),
            Dialog::Subgraph(f) => f.can_submit(),
            Dialog::Vdev(f) => !f.name.trim().is_empty(),
            _ => true,
        }
    }

    fn field(&mut self) -> Option<&mut String> {
        match self {
            Dialog::PresetSave { name, .. }
            | Dialog::Template { name }
            | Dialog::Rename { name, .. }
            | Dialog::RenamePort { name, .. } => Some(name),
            Dialog::Subgraph(f) => Some(&mut f.name),
            Dialog::Vdev(f) => Some(&mut f.name),
            _ => None,
        }
    }
}

fn delete_note(plan: &Delete) -> String {
    let mut notes = Vec::new();
    if !plan.hide.is_empty() {
        notes.push("Hidden nodes keep working and stay hidden after a restart. The warning triangle at the top right of the graph lists them and brings them back.");
    }
    if plan.removes_for_good() {
        notes.push("Removing can\u{2019}t be undone.");
    }
    notes.join("\n")
}

pub(super) fn reject(state: &mut State, graph: &mut GraphView) {
    if let Some(Dialog::DeleteSelection) = state.dialog.take() {
        graph.cancel_delete();
    }
    state.focus = None;
}

pub(super) fn enter(state: &mut State, graph: &mut GraphView, cx: &mut Cx) {
    if matches!(state.dialog, Some(Dialog::DeleteSelection)) {
        accept(state, graph, cx);
    }
}

fn accept(state: &mut State, graph: &mut GraphView, cx: &mut Cx) {
    let Some(dialog) = state.dialog.take() else {
        return;
    };
    state.focus = None;
    match dialog {
        Dialog::PresetSave { node_id, name, .. } => {
            cx.ctl().save_plugin_preset(node_id, name.trim().to_string());
            cx.ctl().presets_changed();
        }
        Dialog::Template { name } => {
            cx.ctl().save_subgraph_template(graph.template_subgraph_id.clone(), name.trim().to_string());
        }
        Dialog::DeleteSubgraph { subgraph_id, .. } => cx.ctl().delete_subgraph(subgraph_id),
        Dialog::DeleteSelection => graph.perform_delete(cx),
        Dialog::Rename { node_id, name } => {
            let name = name.trim().to_string();
            if let Some(id) = node_id.filter(|_| !name.is_empty()) {
                cx.ctl().rename_plugin(id, name);
            }
        }
        Dialog::RenamePort { port_id, name } => {
            cx.ctl().rename_port(port_id, name.trim().to_string());
            cx.ctl().presets_changed();
        }
        Dialog::Subgraph(form) => {
            let cfg = form.config().to_string();
            if form.create {
                let anchor = graph.group_anchor;
                cx.ctl().desk(move |desk, ctl| desk.create_subgraph(&form.node_ids, cfg, anchor, ctl));
                graph.clear_selection();
            } else {
                cx.ctl().update_subgraph(form.subgraph_id, cfg);
            }
        }
        Dialog::Vdev(form) => {
            let name = form.name.trim().to_string();
            if form.vdev_id.is_empty() {
                let kind = if form.kind_index == 1 { "source" } else { "sink" };
                cx.ctl().add_virtual_device(name, kind.to_string(), form.channels);
            } else {
                cx.ctl().update_virtual_device(form.vdev_id, name, form.channels);
            }
        }
    }
}

pub(super) fn update(state: &mut State, msg: DialogMsg, graph: &mut GraphView, cx: &mut Cx) -> Task<Msg> {
    match msg {
        DialogMsg::Input(value) => {
            if let Some(field) = state.dialog.as_mut().and_then(|d| d.field()) {
                *field = value;
            }
        }
        DialogMsg::Submit => {
            let always = matches!(state.dialog, Some(Dialog::Rename { .. } | Dialog::RenamePort { .. }));
            if always || state.dialog.as_ref().is_some_and(|d| d.primary_enabled()) {
                accept(state, graph, cx);
            }
        }
        DialogMsg::Accept => {
            if state.dialog.as_ref().is_some_and(|d| d.primary_enabled()) {
                accept(state, graph, cx);
            }
        }
        DialogMsg::Reject => reject(state, graph),
        DialogMsg::UpdateSelected => {
            if let Some(Dialog::PresetSave { node_id, selected, .. }) = state.dialog.take() {
                cx.ctl().save_plugin_preset(node_id, selected);
                cx.ctl().presets_changed();
                state.focus = None;
            }
        }
        DialogMsg::Step(which, delta) => match (&mut state.dialog, which) {
            (Some(Dialog::Subgraph(f)), Stepper::Inputs) => f.inputs = (f.inputs + delta).clamp(0, 16),
            (Some(Dialog::Subgraph(f)), Stepper::Outputs) => f.outputs = (f.outputs + delta).clamp(0, 16),
            (Some(Dialog::Vdev(f)), Stepper::Channels) => f.channels = (f.channels as i32 + delta).clamp(1, 16) as u32,
            _ => {}
        },
        DialogMsg::Toggle(which, on) => {
            if let Some(Dialog::Subgraph(f)) = &mut state.dialog {
                match which {
                    Switch::MidiIn => f.midi_in = on,
                    Switch::MidiOut => f.midi_out = on,
                    Switch::AsSink => f.as_sink = on,
                    Switch::AsSource => f.as_source = on,
                }
            }
        }
        DialogMsg::Kind(i) => {
            if let Some(Dialog::Vdev(f)) = &mut state.dialog
                && f.vdev_id.is_empty()
            {
                f.kind_index = i;
            }
        }
    }
    Task::none()
}

fn d(m: DialogMsg) -> Msg {
    Msg::Dialog(m)
}

fn field<'a>(c: Colors, placeholder: &str, value: &str) -> Element<'a, Msg> {
    widgets::text_field(c, placeholder, value)
        .id(FIELD_ID)
        .on_input(|v| d(DialogMsg::Input(v)))
        .on_submit(d(DialogMsg::Submit))
        .width(Length::Fill)
        .into()
}

fn caption<'a>(c: Colors, content: String) -> Element<'a, Msg> {
    text(content).size(size::CAPTION).font(SANS).color(c.text_muted).width(Length::Fill).into()
}

fn body_text<'a>(c: Colors, content: String) -> Element<'a, Msg> {
    text(content).size(size::BODY).font(SANS).color(c.text_primary).width(Length::Fill).into()
}

fn stepper<'a>(c: Colors, label: &str, value: i32, from: i32, to: i32, which: Stepper) -> Element<'a, Msg> {
    let minus = widgets::icon_button(c, "minus").compact().width(26).on_press_maybe((value > from).then(|| d(DialogMsg::Step(which, -1))));
    let plus = widgets::icon_button(c, "plus").compact().width(26).on_press_maybe((value < to).then(|| d(DialogMsg::Step(which, 1))));
    row![
        text(label.to_string()).size(size::BODY).font(SANS).color(c.text_primary).width(Length::Fill),
        minus,
        container(text(value.to_string()).size(size::VALUE).font(MONO).color(c.text_primary))
            .width(28)
            .align_x(iced::alignment::Horizontal::Center),
        plus,
    ]
    .spacing(6)
    .align_y(Vertical::Center)
    .into()
}

fn switch<'a>(c: Colors, label: &str, checked: bool, enabled: bool, which: Switch) -> Element<'a, Msg> {
    let on = enabled.then_some(move |v| d(DialogMsg::Toggle(which, v)));
    row![
        text(label.to_string()).size(size::BODY).font(widgets::sans(widgets::MEDIUM)).color(c.text_primary),
        widgets::switch(c, checked, None, on, false),
    ]
    .spacing(8)
    .align_y(Vertical::Center)
    .into()
}

fn gap<'a>() -> Element<'a, Msg> {
    space().height(4).into()
}

fn subgraph_body<'a>(c: Colors, f: &SubgraphForm) -> Element<'a, Msg> {
    let mut col = column![].spacing(8).width(Length::Fill);
    if f.create {
        col = col.push(caption(c, f.intro()));
    }
    col = col
        .push(widgets::section_label(c, "Name"))
        .push(field(c, "e.g. Mic Chain", &f.name))
        .push(gap())
        .push(widgets::section_label(c, "Channels"))
        .push(stepper(c, "Inputs", f.inputs, 0, 16, Stepper::Inputs))
        .push(stepper(c, "Outputs", f.outputs, 0, 16, Stepper::Outputs))
        .push(switch(c, "MIDI in", f.midi_in, !f.as_sink, Switch::MidiIn))
        .push(switch(c, "MIDI out", f.midi_out, !f.as_source, Switch::MidiOut));
    if !f.nested {
        let who = f.device_name();
        col = col
            .push(gap())
            .push(widgets::section_label(c, "Show to apps as a device"))
            .push(switch(c, "Output device", f.as_sink, f.inputs > 0, Switch::AsSink))
            .push(caption(c, format!("Apps can play into \u{201c}{who} In\u{201d}, like any speaker.")))
            .push(switch(c, "Input device", f.as_source, f.outputs > 0, Switch::AsSource))
            .push(caption(
                c,
                format!("Apps can record from \u{201c}{who} Out\u{201d}, like a microphone (pick it in Discord)."),
            ));
    }
    col.into()
}

pub fn vdev_kind_text(kind_index: usize) -> &'static str {
    if kind_index == 0 {
        "A sink apps can play into. Its output goes wherever your rules, the default node or your wires send it."
    } else {
        "A source apps can record from. Wire anything into it on the graph."
    }
}

fn vdev_body<'a>(c: Colors, f: &VdevForm) -> Element<'a, Msg> {
    column![
        widgets::section_label(c, "Name"),
        field(c, "e.g. Comms Sink", &f.name),
        gap(),
        widgets::section_label(c, "Type"),
        widgets::segmented(c, &["Output device", "Input device"], f.kind_index, |i| d(DialogMsg::Kind(i))),
        caption(c, vdev_kind_text(f.kind_index).to_string()),
        gap(),
        stepper(c, "Channels", f.channels as i32, 1, 16, Stepper::Channels),
        caption(c, "Virtual devices exist while ZestBay runs (keep it in the tray).".to_string()),
    ]
    .spacing(8)
    .width(Length::Fill)
    .into()
}

pub(super) fn view<'a>(dialog: &'a Dialog, graph: &'a GraphView, vcx: &Vcx<'a>) -> Element<'a, Msg> {
    let c = vcx.colors;
    let fit = |w: f32| (vcx.size.width - 2.0 * dim::DIALOG_PADDING).min(w);
    let enabled = dialog.primary_enabled();
    let primary = |label: &str| (label.to_string(), enabled.then(|| d(DialogMsg::Accept)));
    let spec: DialogSpec<'a, Msg> = match dialog {
        Dialog::PresetSave { selected, name, .. } => {
            let trimmed = name.trim();
            let exists = graph.preset_save_names.iter().any(|n| n == trimmed);
            let mut col = column![
                field(c, "New preset name", name),
                caption(
                    c,
                    if exists {
                        "A preset with this name exists; saving replaces its values with the current settings."
                    } else {
                        "Saves the current parameter values as a new preset for this plugin."
                    }
                    .to_string()
                ),
            ]
            .spacing(8)
            .width(Length::Fill);
            if !selected.is_empty() {
                col = col.push(
                    widgets::button(c, format!("Update \u{201c}{selected}\u{201d} with the current settings"))
                        .on_press(d(DialogMsg::UpdateSelected)),
                );
            }
            let (label, on) = primary(if exists { "Replace preset" } else { "Save as new preset" });
            DialogSpec::new("Save preset", col).primary(label, on).width(380.0)
        }
        Dialog::Template { name } => {
            let col = column![
                field(c, "Template name", name),
                caption(
                    c,
                    "Saves the plugins with their settings and wiring. Insert it again from Add plugin \u{203a} Subgraphs."
                        .to_string()
                ),
            ]
            .spacing(8)
            .width(Length::Fill);
            let (label, on) = primary("Save template");
            DialogSpec::new("Save as template", col).primary(label, on).width(380.0)
        }
        Dialog::DeleteSubgraph { name, plugins, nested, .. } => {
            let (label, on) = primary("Delete");
            DialogSpec::new("Delete subgraph?", body_text(c, delete_subgraph_text(name, *plugins, *nested)))
                .primary(label, on)
                .width(400.0)
        }
        Dialog::DeleteSelection => {
            let plan = graph.delete_plan.as_ref();
            let mut col = column![].spacing(6).width(Length::Fill);
            for line in plan.iter().flat_map(|plan| &plan.lines) {
                col = col.push(body_text(c, format!("\u{2022}  {line}")));
            }
            col = col.push(
                container(
                    text(plan.map(delete_note).unwrap_or_default())
                        .size(size::BODY)
                        .font(SANS)
                        .color(c.text_muted)
                        .width(Length::Fill),
                )
                .padding(Padding { top: 6.0, ..Padding::ZERO }),
            );
            let (title, action) = match plan.filter(|plan| plan.only_hides()).map(|plan| plan.hide.len()) {
                Some(1) => ("Hide node?", "Hide"),
                Some(_) => ("Hide nodes?", "Hide"),
                None => ("Delete selection?", "Delete"),
            };
            let (label, on) = primary(action);
            DialogSpec::new(title, col).primary(label, on).width(420.0)
        }
        Dialog::Rename { name, .. } => {
            let (label, on) = primary("Rename");
            DialogSpec::new("Rename plugin", field(c, "New name", name)).primary(label, on).width(360.0)
        }
        Dialog::RenamePort { name, .. } => {
            let (label, on) = primary("Rename");
            DialogSpec::new("Rename port", field(c, "Port name (empty restores the original)", name))
                .primary(label, on)
                .width(360.0)
        }
        Dialog::Subgraph(f) => {
            let (label, on) = primary(if f.create { "Create subgraph" } else { "Save" });
            DialogSpec::new(f.title(), subgraph_body(c, f)).primary(label, on).width(fit(480.0))
        }
        Dialog::Vdev(f) => {
            let new = f.vdev_id.is_empty();
            let (label, on) = primary(if new { "Add device" } else { "Save" });
            DialogSpec::new(if new { "Add virtual device" } else { "Edit virtual device" }, vdev_body(c, f))
                .primary(label, on)
                .width(fit(440.0))
        }
    };
    widgets::dialog(c, spec.secondary("Cancel", d(DialogMsg::Reject)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn req(load: serde_json::Value, nested: bool, ids: Vec<u32>) -> SubgraphDialogRequest {
        SubgraphDialogRequest {
            mode: SubgraphDialogMode::Create,
            node_ids: ids,
            plugin_count: 1,
            nested,
            subgraph_id: String::new(),
            load,
        }
    }

    #[test]
    fn subgraph_form_loads_defaults_like_the_dialog() {
        let f = SubgraphForm::load(req(serde_json::json!({ "name": "Chain" }), false, vec![]));
        assert_eq!((f.inputs, f.outputs), (2, 2));
        assert!(!f.midi_in && !f.as_sink);
        assert_eq!(f.title(), "New subgraph");
        let f = SubgraphForm::load(req(serde_json::json!({ "name": "x", "inputs": 0, "asSink": true }), true, vec![4]));
        assert_eq!(f.inputs, 0);
        assert!(!f.as_sink);
        assert_eq!(f.title(), "Group into subgraph");
        assert_eq!(f.intro(), "1 plugin move into the subgraph. Wires from outside are rerouted through its inputs and outputs.");
    }

    #[test]
    fn subgraph_config_drops_midi_hidden_by_devices() {
        let mut f = SubgraphForm::load(req(serde_json::json!({ "name": " Mic " }), false, vec![]));
        f.midi_in = true;
        f.as_sink = true;
        let cfg = f.config();
        assert_eq!(cfg["name"], "Mic");
        assert_eq!(cfg["midiIn"], false);
        assert_eq!(cfg["asSink"], true);
        f.inputs = 0;
        f.outputs = 0;
        f.midi_in = false;
        assert!(!f.can_submit());
        f.midi_out = true;
        assert!(f.can_submit());
        f.name = "  ".into();
        assert!(!f.can_submit());
        assert_eq!(f.device_name(), "the subgraph");
    }

    #[test]
    fn delete_subgraph_text_lists_contents() {
        assert_eq!(delete_subgraph_text("A", 0, 0), "\u{201c}A\u{201d} is empty and will be removed.");
        assert_eq!(
            delete_subgraph_text("A", 2, 1),
            "\u{201c}A\u{201d} and everything inside it will be removed: 2 plugins and 1 nested subgraph. To keep them, use Ungroup instead."
        );
    }
}
