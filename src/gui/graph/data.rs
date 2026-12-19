use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::Instant;

use iced::Point;

use super::GraphView;
use super::subgraphs::Viewport;
use super::types::{AudioDevice, LinkData, NodeData, PortData, SortedPorts};
use crate::gui::model::port_order;
use crate::gui::screen::Cx;

fn parse_list<T: serde::de::DeserializeOwned>(json: &str) -> Vec<T> {
    let values: Vec<serde_json::Value> = serde_json::from_str(json).unwrap_or_default();
    values.into_iter().filter_map(|v| serde_json::from_value(v).ok()).collect()
}

impl GraphView {
    pub fn reload_session_data(&mut self, cx: &mut Cx) {
        self.viewport_save_at = None;
        self.viewport_loaded = false;
        self.layout_loaded = false;
        self.hidden_loaded = false;
        self.pinned_loaded = false;
        self.node_styles_loaded = false;
        self.saved_layout.clear();
        self.hidden_nodes.clear();
        self.snap_suspended.clear();
        self.snap_unanchored_since.clear();
        self.snap_seen_anchored.clear();
        self.removed_meter_keys.clear();
        self.pending_meter_attach.clear();
        self.pinned_nodes.clear();
        self.node_positions.clear();
        self.placed_key_by_id.clear();
        self.placed_base_by_id.clear();
        self.appeared_at.clear();
        self.auto_placed.clear();
        self.awaiting_link_placement.clear();
        self.pending_plugin_position = None;
        self.awaited_plugins.clear();
        self.added_nodes.clear();
        self.selected_nodes.clear();
        self.selected_links.clear();
        self.selected_blocks.clear();
        self.clear_undo();
        self.quiet_cues();
        self.default_node_key.clear();
        self.current_subgraph.clear();
        self.current_subgraph_name.clear();
        self.subgraph_path.clear();
        self.main_viewport = None;
        self.zoom = 1.0;
        self.pan_x = 0.0;
        self.pan_y = 0.0;
        self.refresh_data(cx);
    }

    pub fn show_toast(&mut self, message: impl Into<String>) {
        self.toast = Some(super::Toast { text: message.into(), at: Instant::now() });
    }

    pub fn find_link_data(&self, link_id: u32) -> Option<&LinkData> {
        self.links.iter().find(|l| l.id == link_id)
    }

    pub fn refresh_data(&mut self, cx: &mut Cx) {
        self.defer_save_depth += 1;
        self.refresh_data_now(cx);
        self.defer_save_depth -= 1;
        if self.defer_save_depth == 0 {
            if let Some(json) = self.pending_layout_json.take() {
                cx.ctl().save_layout(json);
            }
            if let Some(json) = self.pending_pinned_json.take() {
                cx.ctl().save_pinned(json);
            }
        }
    }

    pub fn refresh_data_now(&mut self, cx: &mut Cx) {
        self.sync_subgraph_view(cx);
        self.load_viewport_once(cx);
        self.load_layout_once(cx);
        self.load_hidden_once(cx);
        self.load_pinned_once(cx);
        self.load_node_styles_once(cx);

        self.load_graph_data(cx);
        self.load_ports(cx);
        self.mark_connected_ports();
        self.rebuild_node_layouts();
        self.update_snap_states(cx);
        self.unique_key_by_id = self.build_unique_layout_keys();
        self.calculate_node_widths();
        self.widths_dirty = true;

        self.index_port_media_types();

        self.forget_gone_nodes();
        self.prune_selection();
        self.prune_local_plugin_state();

        let appeared = self.place_appeared_nodes(cx);
        self.retry_awaiting_placement(cx);
        self.settle_auto_placed(cx);
        self.settle_added_nodes(cx);

        self.note_appeared(&appeared);
        self.process_pending_meter_attach(cx);

        self.fit_view_if_needed();
        self.request_paint();
    }

    pub fn sync_subgraph_view(&mut self, cx: &mut Cx) {
        let view = cx.ctl().get_subgraph_view();
        if view == self.current_subgraph {
            return;
        }
        let info = if view.is_empty() { None } else { self.subgraph_info(&view, cx) };
        let vp: Option<Viewport> = if view.is_empty() { self.main_viewport } else { info.as_ref().and_then(|i| i.view) };
        if let Some(v) = vp.filter(|v| v.zoom != 0.0) {
            self.zoom = v.zoom;
            self.pan_x = v.pan_x;
            self.pan_y = v.pan_y;
        }
        self.current_subgraph_name = info.map(|i| i.name).unwrap_or_default();
        self.subgraph_path = self.subgraph_path_to(&view, cx);
        self.current_subgraph = view;
    }

    pub fn load_viewport_once(&mut self, cx: &mut Cx) {
        if self.viewport_loaded {
            return;
        }
        let vp: serde_json::Value = Cx::json(&cx.ctl().get_viewport_json());
        let num = |k: &str| vp.get(k).and_then(|v| v.as_f64()).map(|v| v as f32);
        if let Some(v) = num("panX") {
            self.pan_x = v;
        }
        if let Some(v) = num("panY") {
            self.pan_y = v;
        }
        if let Some(v) = num("zoom") {
            self.zoom = v;
        }
        self.viewport_loaded = true;
        self.viewport_snapshot = (self.pan_x, self.pan_y, self.zoom);
    }

    pub fn load_layout_once(&mut self, cx: &mut Cx) {
        if self.layout_loaded {
            return;
        }
        self.saved_layout = Cx::json(&cx.ctl().get_layout_json());
        self.layout_loaded = true;
        let def = cx.ctl().get_default_node();
        if !def.is_empty() {
            self.default_node_key = def;
        }
    }

    pub fn load_hidden_once(&mut self, cx: &mut Cx) {
        if self.hidden_loaded {
            return;
        }
        let arr: Vec<String> = Cx::json(&cx.ctl().get_hidden_json());
        self.hidden_nodes = arr.into_iter().collect();
        self.docked_meters = Cx::json(&cx.ctl().get_docked_meters_json());
        for k in self.docked_meters.keys() {
            self.hidden_nodes.insert(k.clone());
        }
        self.hidden_loaded = true;
    }

    pub fn load_pinned_once(&mut self, cx: &mut Cx) {
        if self.pinned_loaded {
            return;
        }
        let arr: Vec<String> = Cx::json(&cx.ctl().get_pinned_json());
        self.pinned_nodes = arr.into_iter().collect();
        self.pinned_loaded = true;
    }

    pub fn load_node_styles_once(&mut self, cx: &mut Cx) {
        if self.node_styles_loaded {
            return;
        }
        self.node_styles = Cx::json(&cx.ctl().get_node_styles_json());
        self.node_styles_loaded = true;
    }

    pub fn refresh_audio_devices(&mut self, cx: &mut Cx) {
        self.audio_devices = Cx::json::<Vec<AudioDevice>>(&cx.ctl().get_devices_json());
    }

    pub fn load_graph_data(&mut self, cx: &mut Cx) {
        self.refresh_audio_devices(cx);
        self.nodes = parse_list::<NodeData>(&cx.ctl().get_nodes_json());
        self.links = parse_list::<LinkData>(&cx.ctl().get_links_json());
        self.node_index = self.nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        self.update_meter_node_ids();
        self.refresh_preset_info(cx);
        self.blocked_pairs = parse_list(&cx.ctl().get_blocked_pairs_json());
        self.prune_selected_blocks();
    }

    pub fn load_ports(&mut self, cx: &mut Cx) {
        let mut by_node = HashMap::new();
        let mut owner = HashMap::new();
        for n in &self.nodes {
            let ports: Vec<PortData> = parse_list(&cx.ctl().get_ports_json(n.id));
            for p in &ports {
                owner.insert(p.id, n.id);
            }
            by_node.insert(n.id, ports);
        }
        self.ports_by_node = by_node;
        self.port_owner = owner;
        if self.insert_preview.is_some()
            && let Some(id) = self.drag_node_id
        {
            self.insert_preview = None;
            self.update_insert_preview(Some(id), cx);
        }
    }

    pub fn mark_connected_ports(&mut self) {
        let mut set = HashSet::new();
        for l in &self.links {
            set.insert(l.output_port_id);
            set.insert(l.input_port_id);
        }
        self.connected_ports = set;
    }

    pub fn rebuild_node_layouts(&mut self) {
        let mut sorted_map = HashMap::new();
        let mut layouts = HashMap::new();
        let mut heights = HashMap::new();
        for n in &self.nodes {
            let ports = self.ports_by_node.get(&n.id).cloned().unwrap_or_default();
            let mut inputs: Vec<PortData> = ports.iter().filter(|p| p.direction == "Input").cloned().collect();
            let mut outputs: Vec<PortData> = ports.iter().filter(|p| p.direction == "Output").cloned().collect();
            inputs.sort_by(port_order);
            outputs.sort_by(port_order);
            let sorted = SortedPorts { inputs, outputs };
            let lay = self.compute_node_layout(n, &sorted);
            heights.insert(n.id, lay.height);
            layouts.insert(n.id, lay);
            sorted_map.insert(n.id, sorted);
        }
        self.sorted_ports_by_node = sorted_map;
        self.node_layouts = layouts;
        self.node_heights = heights;
    }

    pub fn index_port_media_types(&mut self) {
        let mut media = HashMap::new();
        for ports in self.ports_by_node.values() {
            for p in ports {
                media.insert(p.id, p.media().to_string());
            }
        }
        self.port_media_types = media;
    }

    pub fn forget_gone_nodes(&mut self) {
        let live: HashSet<u32> = self.nodes.iter().map(|n| n.id).collect();
        self.node_positions.retain(|id, _| live.contains(id));
        self.awaiting_link_placement.retain(|id| live.contains(id));
        self.auto_placed.retain(|id| live.contains(id));
        self.placed_key_by_id.retain(|id, _| live.contains(id));
        self.placed_base_by_id.retain(|id, _| live.contains(id));
        self.appeared_at.retain(|id, _| live.contains(id));
    }

    pub fn prune_selection(&mut self) {
        let keep: BTreeMap<u32, String> = self
            .selected_nodes
            .iter()
            .filter(|(id, key)| self.find_node_data(**id).is_some_and(|n| n.key() == key.as_str()))
            .map(|(id, k)| (*id, k.clone()))
            .collect();
        if keep.len() != self.selected_nodes.len() {
            self.selected_nodes = keep;
        }
        let links: HashMap<u32, &LinkData> = self.links.iter().map(|l| (l.id, l)).collect();
        self.selected_links.retain(|id, sig| sig.matches(links.get(id).copied()));
    }

    pub fn prune_local_plugin_state(&mut self) {
        let nodes: HashMap<u32, &NodeData> = self.nodes.iter().map(|n| (n.id, n)).collect();
        self.local_bypass_state
            .retain(|id, _| nodes.get(id).is_some_and(|n| n.plugin_bypassed.is_none()));
        self.local_enabled_state
            .retain(|id, _| nodes.get(id).is_some_and(|n| n.plugin_enabled.is_none()));
    }

    pub fn place_appeared_nodes(&mut self, cx: &mut Cx) -> Vec<u32> {
        self.refresh_seq += 1;
        let now = Instant::now();
        let mut appeared = Vec::new();
        let nodes = self.nodes.clone();
        for n in &nodes {
            let key = self.unique_key_by_id.get(&n.id).cloned().unwrap_or_default();
            let base = n.key().to_string();
            if self.node_positions.contains_key(&n.id) {
                self.rekey_placed_node(n, &key, &base, cx);
                continue;
            }
            self.placed_key_by_id.insert(n.id, key.clone());
            self.placed_base_by_id.insert(n.id, base);
            self.appeared_at.insert(n.id, (now, self.refresh_seq));
            appeared.push(n.id);
            let restoring = !self.is_awaited(n) && !key.is_empty() && self.saved_layout.contains_key(&key);
            self.place_new_node(n, &key, cx);
            if !restoring && n.kind == "Plugin" && !n.key().is_empty() && !self.pinned_nodes.contains(n.key()) {
                self.pinned_nodes.insert(n.key().to_string());
                self.persist_pinned(cx);
            }
        }
        appeared
    }

    pub fn rekey_placed_node(&mut self, n: &NodeData, key: &str, base: &str, cx: &mut Cx) {
        let Some(placed) = self.placed_key_by_id.get(&n.id).cloned() else {
            return;
        };
        if placed == key {
            return;
        }
        let saved = if key.is_empty() { None } else { self.saved_layout.get(key).copied() };
        match saved {
            Some(s) if !self.is_added(n.id) && self.placed_base_by_id.get(&n.id).map(String::as_str) != Some(base) => {
                self.node_positions.insert(n.id, Point::new(s[0], s[1]));
                self.auto_placed.remove(&n.id);
                self.awaiting_link_placement.remove(&n.id);
            }
            _ => self.persist_layout(cx),
        }
        self.placed_key_by_id.insert(n.id, key.to_string());
        self.placed_base_by_id.insert(n.id, base.to_string());
    }

    pub fn place_new_node(&mut self, n: &NodeData, key: &str, cx: &mut Cx) {
        if self.place_awaited(n, cx) {
            return;
        }
        let saved = if key.is_empty() { None } else { self.saved_layout.get(key).copied() };
        if let Some(s) = saved {
            let restored = Point::new(s[0], s[1]);
            self.node_positions.insert(n.id, restored);
            if !self.node_is_pinned(n)
                && !self.is_hidden_key(n.layout_key.as_deref())
                && self.spot_is_taken(n, restored.x, restored.y)
            {
                let spot = self.find_free_spot(n, restored.x, restored.y, 0).unwrap_or(restored);
                self.node_positions.insert(n.id, spot);
                self.persist_layout(cx);
            }
        } else {
            self.auto_placed.insert(n.id);
            if !self.place_near_peer(n, cx) {
                let a = self.provisional_anchor(n);
                let spot = self.find_free_spot(n, a.x, a.y, a.dir).unwrap_or(Point::new(a.x, a.y));
                self.node_positions.insert(n.id, spot);
                self.persist_layout(cx);
                if !self.node_is_pinned(n) {
                    self.awaiting_link_placement.insert(n.id);
                }
            }
        }
    }

    pub fn retry_awaiting_placement(&mut self, cx: &mut Cx) {
        let mut still = BTreeSet::new();
        let ids: Vec<u32> = self.awaiting_link_placement.iter().copied().collect();
        for id in ids {
            let Some(n) = self.find_node_data(id).cloned() else {
                continue;
            };
            if self.node_is_pinned(&n) || !self.is_fresh(n.id) || self.node_id_is_hidden(n.id) {
                continue;
            }
            if self.place_near_peer(&n, cx) {
                continue;
            }
            if !self.node_has_links(n.id) {
                still.insert(id);
            }
        }
        self.awaiting_link_placement = still;
    }

    pub fn settle_auto_placed(&mut self, cx: &mut Cx) {
        let ids: Vec<u32> = self.auto_placed.iter().copied().collect();
        for id in ids {
            if self.awaiting_link_placement.contains(&id) {
                continue;
            }
            let Some(n) = self.find_node_data(id).cloned() else {
                continue;
            };
            if self.node_is_pinned(&n) || self.node_id_is_hidden(n.id) {
                continue;
            }
            if !self.is_fresh(n.id) {
                self.auto_placed.remove(&id);
                continue;
            }
            if self.node_has_backward_link(id) {
                self.auto_placed.remove(&id);
                self.place_near_peer(&n, cx);
            }
        }
    }

    pub fn fit_view_if_needed(&mut self) {
        let (w, h) = (self.width(), self.height());
        if !self.initial_view_checked && !self.nodes.is_empty() && w > 0.0 && h > 0.0 {
            self.initial_view_checked = true;
            if let Some(b) = self.content_bounds()
                && (b.right * self.zoom + self.pan_x < 0.0
                    || b.left * self.zoom + self.pan_x > w
                    || b.bottom * self.zoom + self.pan_y < 0.0
                    || b.top * self.zoom + self.pan_y > h)
            {
                self.fit_to_view();
            }
        }
        if self.fit_after_refresh && !self.nodes.is_empty() && w > 0.0 && h > 0.0 {
            self.fit_after_refresh = false;
            self.fit_later = true;
        }
    }
}
