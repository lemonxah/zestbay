use serde::Deserialize;

use super::{ContextRequest, GraphView};
use crate::gui::backend::shown::parse;
use crate::gui::screen::Cx;

#[derive(Debug, Clone, Copy, Default, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Viewport {
    pub pan_x: f32,
    pub pan_y: f32,
    pub zoom: f32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SubgraphInfo {
    pub id: String,
    pub name: String,
    pub parent: String,
    pub view: Option<Viewport>,
    pub raw: serde_json::Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PathEntry {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubgraphDialogMode {
    Create,
    Edit,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SubgraphDialogRequest {
    pub mode: SubgraphDialogMode,
    pub node_ids: Vec<u32>,
    pub plugin_count: u32,
    pub nested: bool,
    pub subgraph_id: String,
    pub load: serde_json::Value,
}

pub fn list(root: &serde_json::Value) -> Vec<SubgraphInfo> {
    let subgraphs = root.get("subgraphs").and_then(|v| v.as_array());
    subgraphs.into_iter().flatten().map(SubgraphInfo::read).collect()
}

impl SubgraphInfo {
    fn read(raw: &serde_json::Value) -> Self {
        let text = |k: &str| raw.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        Self {
            id: text("id"),
            name: text("name"),
            parent: text("parent"),
            view: raw.get("view").and_then(|v| serde_json::from_value(v.clone()).ok()),
            raw: raw.clone(),
        }
    }
}

struct VdevSettings {
    name: String,
    channels: u32,
    kind_index: usize,
}

impl Default for VdevSettings {
    fn default() -> Self {
        Self { name: "Virtual Sink".into(), channels: 2, kind_index: 0 }
    }
}

impl VdevSettings {
    fn find(list: &[serde_json::Value], id: &str) -> Option<Self> {
        let text = |d: &serde_json::Value, k: &str| d.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let device = list.iter().find(|d| text(d, "id") == id)?;
        Some(Self {
            name: text(device, "name"),
            channels: device.get("channels").and_then(|v| v.as_u64()).unwrap_or(2) as u32,
            kind_index: usize::from(text(device, "kind") == "source"),
        })
    }
}

impl GraphView {
    pub fn has_selection(&self) -> bool {
        !self.selected_links.is_empty() || !self.selected_nodes.is_empty() || !self.selected_blocks.is_empty()
    }

    pub fn selected_plugin_ids(&self) -> Vec<u32> {
        self.selected_nodes
            .keys()
            .filter(|id| self.find_node_data(**id).is_some_and(|n| n.kind == "Plugin"))
            .copied()
            .collect()
    }

    pub fn subgraph_info(&self, id: &str, cx: &mut Cx) -> Option<SubgraphInfo> {
        cx.shown.subgraphs.iter().find(|s| s.id == id).cloned()
    }

    pub fn subgraph_path_to(&self, id: &str, cx: &mut Cx) -> Vec<PathEntry> {
        let mut path = Vec::new();
        if id.is_empty() {
            return path;
        }
        let list = &cx.shown.subgraphs;
        let mut cur = id.to_string();
        while !cur.is_empty() && path.len() < 64 {
            let Some(s) = list.iter().find(|s| s.id == cur) else {
                break;
            };
            path.insert(0, PathEntry { id: cur.clone(), name: s.name.clone() });
            cur = s.parent.clone();
        }
        path
    }

    pub fn new_empty_subgraph(&mut self, cx: &mut Cx) {
        let at = self
            .context_canvas_pos
            .unwrap_or_else(|| self.to_canvas(self.width() / 2.0, self.height() / 2.0));
        self.group_anchor = Some(at);
        cx.ask(
            |ctl| parse::<serde_json::Value>(&ctl.infer_subgraph_io("[]".into())),
            |graph: &mut Self, io, _| {
                let name = io.get("name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("Chain");
                graph.context_request = Some(ContextRequest::SubgraphDialog(SubgraphDialogRequest {
                    mode: SubgraphDialogMode::Create,
                    node_ids: Vec::new(),
                    plugin_count: 0,
                    nested: !graph.current_subgraph.is_empty(),
                    subgraph_id: String::new(),
                    load: serde_json::json!({ "name": name, "inputs": 2, "outputs": 2 }),
                }));
            },
        );
    }

    pub fn group_into_subgraph(&mut self, node_id: Option<u32>, cx: &mut Cx) {
        let mut ids = self.selected_plugin_ids();
        if let Some(id) = node_id
            && !ids.contains(&id)
        {
            ids = vec![id];
        }
        if ids.is_empty() {
            return;
        }
        self.group_anchor = None;
        let ids_json = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into());
        cx.ask(
            move |ctl| parse::<serde_json::Value>(&ctl.infer_subgraph_io(ids_json)),
            move |graph: &mut Self, io, _| {
                let plugins = io.get("plugins").and_then(|v| v.as_u64()).filter(|p| *p > 0).unwrap_or(ids.len() as u64);
                graph.context_request = Some(ContextRequest::SubgraphDialog(SubgraphDialogRequest {
                    mode: SubgraphDialogMode::Create,
                    node_ids: ids,
                    plugin_count: plugins as u32,
                    nested: !graph.current_subgraph.is_empty(),
                    subgraph_id: String::new(),
                    load: io,
                }));
            },
        );
    }

    pub fn open_subgraph_editor(&mut self, id: &str, cx: &mut Cx) {
        let Some(info) = self.subgraph_info(id, cx) else {
            return;
        };
        self.context_request = Some(ContextRequest::SubgraphDialog(SubgraphDialogRequest {
            mode: SubgraphDialogMode::Edit,
            node_ids: Vec::new(),
            plugin_count: 0,
            nested: !info.parent.is_empty(),
            subgraph_id: id.to_string(),
            load: info.raw,
        }));
    }

    pub fn open_vdev_editor(&mut self, id: &str, cx: &mut Cx) {
        if id.is_empty() {
            self.open_vdev_dialog(String::new(), VdevSettings::default());
            return;
        }
        let id = id.to_string();
        cx.ask(
            move |ctl| (VdevSettings::find(&parse::<Vec<_>>(&ctl.get_virtual_devices_json()), &id).unwrap_or_default(), id),
            |graph: &mut Self, (settings, id), _| graph.open_vdev_dialog(id, settings),
        );
    }

    fn open_vdev_dialog(&mut self, vdev_id: String, settings: VdevSettings) {
        let VdevSettings { name, channels, kind_index } = settings;
        self.context_request = Some(ContextRequest::VdevDialog { vdev_id, name, channels, kind_index });
    }

    pub fn duplicate_subgraph(&mut self, node_id: u32, cx: &mut Cx) {
        cx.ctl().desk(move |desk, ctl| desk.duplicate_subgraph(node_id, ctl));
    }

    pub fn insert_template(&mut self, file: &str, cx: &mut Cx) {
        let at = self.asked_place();
        let file = file.to_string();
        cx.ctl().desk(move |desk, ctl| desk.insert_template(file, at, ctl));
    }

    pub fn goto_subgraph(&mut self, id: &str, cx: &mut Cx) {
        if id != self.current_subgraph && (id.is_empty() || self.subgraph_info(id, cx).is_some()) {
            cx.ctl().show_subgraph(id.to_string());
        }
    }

    pub(super) fn leave_view(&mut self, left: &str, cx: &mut Cx) {
        let here = Viewport { pan_x: self.pan_x, pan_y: self.pan_y, zoom: self.zoom };
        if left.is_empty() {
            self.main_viewport = Some(here);
            if self.viewport_save_at.take().is_some() {
                self.save_view_of(left, cx);
            }
        } else if self.subgraph_info(left, cx).is_some() {
            self.save_view_of(left, cx);
        }
        self.clear_selection();
        self.quiet_cues();
        self.show_view(here, cx);
        self.tell_view(cx);
    }

    pub(super) fn show_view(&mut self, otherwise: Viewport, cx: &mut Cx) {
        let id = self.current_subgraph.clone();
        let info = self.subgraph_info(&id, cx);
        let saved = if id.is_empty() { self.main_viewport } else { info.as_ref().and_then(|i| i.view) };
        let known = saved.filter(|v| v.zoom != 0.0);
        self.fit_after_refresh = !id.is_empty() && known.is_none();
        let view = known.unwrap_or(otherwise);
        (self.pan_x, self.pan_y) = (view.pan_x, view.pan_y);
        self.zoom = if view.zoom == 0.0 { 1.0 } else { view.zoom };
        self.current_subgraph_name = info.map(|i| i.name).unwrap_or_default();
        self.subgraph_path = self.subgraph_path_to(&id, cx);
    }

    pub fn enter_subgraph(&mut self, id: &str, cx: &mut Cx) {
        if !id.is_empty() {
            self.goto_subgraph(id, cx);
        }
    }

    pub fn exit_subgraph(&mut self, cx: &mut Cx) {
        if self.current_subgraph.is_empty() {
            return;
        }
        let target = if self.subgraph_path.len() > 1 {
            self.subgraph_path[self.subgraph_path.len() - 2].id.clone()
        } else {
            String::new()
        };
        self.goto_subgraph(&target, cx);
    }

    pub fn subgraphs_changed(&mut self, cx: &mut Cx) {
        if self.current_subgraph.is_empty() {
            return;
        }
        let id = self.current_subgraph.clone();
        if let Some(info) = self.subgraph_info(&id, cx) {
            self.current_subgraph_name = info.name;
            self.subgraph_path = self.subgraph_path_to(&id, cx);
        }
    }
}
