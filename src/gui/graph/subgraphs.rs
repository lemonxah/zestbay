use iced::Point;
use serde::Deserialize;

use super::{ContextRequest, GraphView};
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

fn subgraph_list(cx: &mut Cx) -> Vec<SubgraphInfo> {
    let root: serde_json::Value = Cx::json(&cx.ctl().get_subgraphs_json());
    root.get("subgraphs")
        .and_then(|v| v.as_array())
        .map(|list| {
            list.iter()
                .map(|raw| {
                    let text = |k: &str| raw.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
                    SubgraphInfo {
                        id: text("id"),
                        name: text("name"),
                        parent: text("parent"),
                        view: raw.get("view").and_then(|v| serde_json::from_value(v.clone()).ok()),
                        raw: raw.clone(),
                    }
                })
                .collect()
        })
        .unwrap_or_default()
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
        subgraph_list(cx).into_iter().find(|s| s.id == id)
    }

    pub fn subgraph_path_to(&self, id: &str, cx: &mut Cx) -> Vec<PathEntry> {
        let mut path = Vec::new();
        if id.is_empty() {
            return path;
        }
        let list = subgraph_list(cx);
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
        self.group_anchor = Some(self.grid_pos(at));
        let io: serde_json::Value = Cx::json(&cx.ctl().infer_subgraph_io("[]".into()));
        let name = io.get("name").and_then(|v| v.as_str()).filter(|s| !s.is_empty()).unwrap_or("Chain");
        self.context_request = Some(ContextRequest::SubgraphDialog(SubgraphDialogRequest {
            mode: SubgraphDialogMode::Create,
            node_ids: Vec::new(),
            plugin_count: 0,
            nested: !self.current_subgraph.is_empty(),
            subgraph_id: String::new(),
            load: serde_json::json!({ "name": name, "inputs": 2, "outputs": 2 }),
        }));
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
        let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
        for id in &ids {
            if let Some(p) = self.node_positions.get(id) {
                min_x = min_x.min(p.x);
                min_y = min_y.min(p.y);
            }
        }
        self.group_anchor = if min_x.is_finite() { Some(self.grid_pos(Point::new(min_x, min_y))) } else { None };
        let ids_json = serde_json::to_string(&ids).unwrap_or_else(|_| "[]".into());
        let io: serde_json::Value = Cx::json(&cx.ctl().infer_subgraph_io(ids_json));
        let plugins = io.get("plugins").and_then(|v| v.as_u64()).filter(|p| *p > 0).unwrap_or(ids.len() as u64);
        self.context_request = Some(ContextRequest::SubgraphDialog(SubgraphDialogRequest {
            mode: SubgraphDialogMode::Create,
            node_ids: ids,
            plugin_count: plugins as u32,
            nested: !self.current_subgraph.is_empty(),
            subgraph_id: String::new(),
            load: io,
        }));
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
        let mut name = "Virtual Sink".to_string();
        let mut channels = 2u32;
        let mut kind_index = 0usize;
        if !id.is_empty() {
            let list: Vec<serde_json::Value> = Cx::json(&cx.ctl().get_virtual_devices_json());
            for d in list {
                if d.get("id").and_then(|v| v.as_str()) == Some(id) {
                    name = d.get("name").and_then(|v| v.as_str()).unwrap_or_default().to_string();
                    channels = d.get("channels").and_then(|v| v.as_u64()).unwrap_or(2) as u32;
                    kind_index = if d.get("kind").and_then(|v| v.as_str()) == Some("source") { 1 } else { 0 };
                }
            }
        }
        self.context_request = Some(ContextRequest::VdevDialog { vdev_id: id.to_string(), name, channels, kind_index });
    }

    pub fn apply_inserted_layout(&mut self, result_json: &str, cx: &mut Cx) -> String {
        #[derive(Deserialize, Default)]
        #[serde(rename_all = "camelCase", default)]
        struct Inserted {
            layout: std::collections::HashMap<String, [f32; 2]>,
            subgraph_id: String,
        }
        let Ok(r) = serde_json::from_str::<Inserted>(result_json) else {
            return String::new();
        };
        for (k, v) in r.layout {
            self.saved_layout.insert(k, v);
        }
        let json = serde_json::to_string(&self.saved_layout).unwrap_or_else(|_| "{}".into());
        cx.ctl().save_layout(json);
        r.subgraph_id
    }

    pub fn duplicate_subgraph(&mut self, node_id: u32, cx: &mut Cx) {
        let Some(node) = self.find_node_data(node_id).cloned() else {
            return;
        };
        let p = self.node_positions.get(&node.id).copied().unwrap_or(Point::ORIGIN);
        let at = self.grid_pos(Point::new(p.x + self.get_node_width(node.id) + 40.0, p.y));
        let result = cx.ctl().duplicate_subgraph(node.subgraph_id.clone().unwrap_or_default(), at.x as f64, at.y as f64);
        self.apply_inserted_layout(&result, cx);
    }

    pub fn insert_template(&mut self, file: &str, cx: &mut Cx) {
        let at = self
            .pending_plugin_position
            .take()
            .unwrap_or_else(|| self.to_canvas(self.width() / 2.0, self.height() / 2.0));
        let at = self.grid_pos(at);
        let result = cx.ctl().insert_subgraph_template(file.to_string(), at.x as f64, at.y as f64);
        self.apply_inserted_layout(&result, cx);
    }

    pub fn goto_subgraph(&mut self, id: &str, cx: &mut Cx) {
        if id == self.current_subgraph {
            return;
        }
        let info = if id.is_empty() { None } else { self.subgraph_info(id, cx) };
        if !id.is_empty() && info.is_none() {
            return;
        }
        let here = Viewport { pan_x: self.pan_x, pan_y: self.pan_y, zoom: self.zoom };
        if self.current_subgraph.is_empty() {
            self.main_viewport = Some(here);
        } else {
            let json = serde_json::json!({ "panX": here.pan_x, "panY": here.pan_y, "zoom": here.zoom }).to_string();
            cx.ctl().save_subgraph_view_state(self.current_subgraph.clone(), json);
        }
        self.clear_selection();
        self.clear_undo();
        self.quiet_cues();
        self.current_subgraph = id.to_string();
        self.current_subgraph_name = info.as_ref().map(|i| i.name.clone()).unwrap_or_default();
        self.subgraph_path = self.subgraph_path_to(id, cx);
        let view = match &info {
            Some(i) => i.view,
            None => self.main_viewport,
        };
        let known = view.is_some_and(|v| v.zoom != 0.0);
        self.fit_after_refresh = !id.is_empty() && !known;
        if let Some(v) = view.filter(|_| known) {
            self.zoom = v.zoom;
            self.pan_x = v.pan_x;
            self.pan_y = v.pan_y;
        }
        cx.ctl().set_subgraph_view(id.to_string());
        self.request_paint();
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
        match self.subgraph_info(&id, cx) {
            Some(info) => {
                self.current_subgraph_name = info.name;
                self.subgraph_path = self.subgraph_path_to(&id, cx);
            }
            None => self.refresh_data(cx),
        }
    }
}
