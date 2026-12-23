mod edits;
mod history;
mod meters;
mod places;
#[cfg(test)]
pub mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::{Deref, DerefMut};
use std::pin::Pin;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::Point;
use serde::Serialize;
use serde_json::Value;

use super::board::Board;
use super::shown::{Graph, Layout};
use crate::gui::graph::cards::{Look, pick_look};
use crate::gui::graph::GraphView;
use crate::gui::graph::types::AudioDevice;
use crate::gui::model::{pref_bool, pref_f32};
use crate::gui::screen::Cx;
use crate::gui::theme::Metrics;
use crate::ui::controller::AppController;
use history::HistoryEntry;
use meters::MeterJob;

pub use edits::{Chosen, Delete, Deletion, ProfileSwitch};

const SETTLE_WINDOW: Duration = Duration::from_millis(8000);
const SETTLE_AFTER_RULES: i64 = 4000;

pub type Ctl<'a> = Pin<&'a mut AppController>;
pub type Remark = Box<dyn FnOnce(&mut GraphView, &mut Cx) + Send>;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
    pub zoom: f32,
}

#[derive(Debug, Clone, PartialEq)]
struct Added {
    name: String,
    asked: Point,
}

#[derive(Debug, Default)]
struct Unsaved {
    layout: bool,
    hidden: bool,
    docked: bool,
    pinned: bool,
    styles: bool,
}

#[derive(Default)]
pub struct Desk {
    pub board: Board,
    saved_layout: BTreeMap<String, [f32; 2]>,
    unsaved: Unsaved,
    remarks: Vec<Remark>,
    looks: Vec<Look>,
    view: Option<View>,
    settle_window: Option<Duration>,

    awaiting_link_placement: BTreeSet<u32>,
    auto_placed: BTreeSet<u32>,
    placed_key_by_id: HashMap<u32, String>,
    placed_base_by_id: HashMap<u32, String>,
    appeared_at: HashMap<u32, (Instant, u64)>,
    refresh_seq: u64,
    awaited_plugins: HashMap<String, Point>,
    added: BTreeMap<u32, Added>,

    snap_seen_anchored: HashSet<String>,
    snap_suspended: HashSet<String>,
    snap_unanchored_since: HashMap<String, Instant>,
    removed_meter_keys: HashMap<String, Instant>,
    pending_meter_attach: Vec<MeterJob>,
    meter_key_alias: HashMap<String, String>,
    orphan_at: Option<Instant>,

    undo_stack: Vec<HistoryEntry>,
    redo_stack: Vec<HistoryEntry>,
    nudge_entry: Option<HistoryEntry>,
    nudge_at: Option<Instant>,

    device_reset: Option<(Instant, u32, i32)>,
    profile_check: Option<(Instant, ProfileSwitch)>,
}

impl Deref for Desk {
    type Target = Board;

    fn deref(&self) -> &Board {
        &self.board
    }
}

impl DerefMut for Desk {
    fn deref_mut(&mut self) -> &mut Board {
        &mut self.board
    }
}

fn json<T: Serialize + Default>(value: &T) -> String {
    serde_json::to_string(value).or_else(|_| serde_json::to_string(&T::default())).unwrap_or_default()
}

fn due(slot: &mut Option<Instant>, now: Instant) -> bool {
    slot.take_if(|at| now >= *at).is_some()
}

impl Desk {
    pub fn open(&mut self, layout: Layout, session: u64) {
        let old = std::mem::take(self);
        self.remarks = old.remarks;
        let Layout { places, default_node, default_midi, hidden, docked, pinned, styles } = layout;
        self.saved_layout = places;
        self.settle_window = old.settle_window;
        self.view = old.view;
        self.device_reset = old.device_reset;
        self.profile_check = old.profile_check;
        self.board = Board {
            session,
            look: old.board.look,
            metrics: old.board.metrics,
            card_row: old.board.card_row,
            node_max_width: old.board.node_max_width,
            node_spacing: old.board.node_spacing,
            snap_gap: old.board.snap_gap,
            snap_to_grid: old.board.snap_to_grid,
            grid_size: old.board.grid_size,
            audio_devices: old.board.audio_devices,
            expanded_nodes: old.board.expanded_nodes,
            hidden_nodes: hidden.into_iter().chain(docked.keys().cloned()).collect(),
            docked_meters: docked,
            pinned_nodes: pinned.into_iter().collect(),
            node_styles: styles,
            default_node_key: default_node,
            default_midi_key: default_midi,
            ..Board::default()
        };
    }

    pub fn refresh(&mut self, graph: Graph, ctl: &mut Ctl) {
        let Graph { view, nodes, links, ports } = graph;
        if view != self.current_subgraph {
            self.clear_undo();
            self.current_subgraph = view;
        }
        self.node_index = nodes.iter().enumerate().map(|(i, n)| (n.id, i)).collect();
        self.port_owner = ports.iter().flat_map(|(node, ports)| ports.iter().map(|p| (p.id, *node))).collect();
        self.nodes = nodes;
        self.links = links;
        self.ports_by_node = ports;
        self.meter_node_ids = self.nodes.iter().filter(|n| self.is_meter_node(n)).map(|n| n.id).collect();
        self.mark_connected_ports();
        self.match_looks();
        self.rebuild_node_layouts();
        self.update_snap_states();
        self.unique_key_by_id = self.build_unique_layout_keys();
        self.calculate_node_widths();
        self.index_port_media_types();
        self.forget_gone_nodes();
        self.place();
        self.process_pending_meter_attach(ctl);
    }

    pub fn set_cards(&mut self, cards: Vec<(String, zestbay_ctl::Card)>) {
        let looks: Vec<Look> = cards.into_iter().map(|(ext, card)| Look { ext, card }).collect();
        if looks != self.looks {
            self.looks = looks;
            self.match_looks();
            self.measure();
        }
    }

    fn match_looks(&mut self) {
        let nodes = self.board.nodes.iter().filter(|n| !self.board.is_meter_node(n));
        self.board.looks = nodes.filter_map(|n| Some((n.id, Arc::new(pick_look(&self.looks, n)?.clone())))).collect();
    }

    fn place(&mut self) {
        let appeared = self.place_appeared_nodes();
        self.retry_awaiting_placement();
        self.settle_auto_placed();
        self.settle_added_nodes();
        if !appeared.is_empty() {
            self.remark(move |graph, _| graph.note_appeared(&appeared));
        }
    }

    fn measure(&mut self) {
        self.rebuild_node_layouts();
        self.calculate_node_widths();
    }

    pub fn look_from(&mut self, view: View) {
        self.view = Some(view);
    }

    pub fn devices_changed(&mut self, devices: Vec<AudioDevice>) {
        self.audio_devices = devices;
        self.measure();
    }

    pub fn apply_prefs(&mut self, prefs: &Value) {
        if let Some(v) = pref_f32(prefs, "snap_gap_px") {
            self.snap_gap = v;
        }
        let grid = pref_f32(prefs, "grid_size_px").unwrap_or(self.grid_size);
        let snaps = pref_bool(prefs, "snap_to_grid").unwrap_or(self.snap_to_grid);
        if (grid, snaps) != (self.grid_size, self.snap_to_grid) {
            self.grid_size = grid;
            self.snap_to_grid = snaps;
            if snaps {
                self.align_all_to_grid();
            }
        }
        if let Some(v) = pref_f32(prefs, "node_spacing_px") {
            self.node_spacing = v;
        }
        let row = pref_f32(prefs, "card_row_px").unwrap_or(self.card_row);
        let width = pref_f32(prefs, "node_max_width_px").unwrap_or(self.node_max_width);
        self.set_card_size(row, width);
        if let Some(v) = pref_f32(prefs, "rule_settle_ms") {
            let wait = Duration::from_millis((v as i64 + SETTLE_AFTER_RULES).max(0) as u64);
            self.settle_window = Some(wait.max(SETTLE_WINDOW));
        }
    }

    pub fn set_card_size(&mut self, row: f32, max_width: f32) -> usize {
        let (row, max_width) = (row.round(), max_width.round());
        if (row, max_width) == (self.card_row, self.node_max_width) {
            return 0;
        }
        self.card_row = row;
        self.node_max_width = max_width;
        self.metrics = Metrics::new(row, max_width);
        self.respace()
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        let reset = self.device_reset.as_ref().map(|r| r.0);
        let check = self.profile_check.as_ref().map(|c| c.0);
        [self.orphan_at, self.nudge_at, reset, check].into_iter().flatten().min()
    }

    pub fn tick(&mut self, now: Instant, ctl: &mut Ctl) {
        if due(&mut self.orphan_at, now) {
            self.suspend_orphaned_snaps(now);
        }
        if self.nudge_at.is_some_and(|at| now >= at) {
            self.settle_nudge();
        }
        if let Some((_, device, index)) = self.device_reset.take_if(|r| now >= r.0) {
            ctl.as_mut().set_device_profile(device, index);
        }
        if let Some((_, switch)) = self.profile_check.take_if(|c| now >= c.0) {
            self.check_profile(&switch);
        }
    }

    pub fn settle_nudge(&mut self) {
        if self.nudge_at.take().is_some() {
            self.nudge_entry = None;
            self.remember_places();
        }
    }

    pub fn remark(&mut self, remark: impl FnOnce(&mut GraphView, &mut Cx) + Send + 'static) {
        self.remarks.push(Box::new(remark));
    }

    pub fn say(&mut self, text: impl Into<String>) {
        let text = text.into();
        self.remark(move |graph, _| graph.show_toast(text));
    }

    pub fn finish(&mut self, ctl: &mut Ctl) -> Vec<Remark> {
        self.save(ctl);
        self.board.undo = self.undo_stack.last().map(|h| h.label().to_string());
        self.board.redo = self.redo_stack.last().map(|h| h.label().to_string());
        std::mem::take(&mut self.remarks)
    }

    pub fn save(&mut self, ctl: &mut Ctl) {
        let unsaved = std::mem::take(&mut self.unsaved);
        if unsaved.docked {
            ctl.as_mut().save_docked_meters(json(&self.docked_meters));
        }
        if unsaved.hidden {
            ctl.as_mut().save_hidden(json(&self.hidden_to_save()));
        }
        if unsaved.pinned {
            ctl.as_mut().save_pinned(json(&self.pinned_nodes));
        }
        if unsaved.styles {
            ctl.as_mut().save_node_styles(json(&self.node_styles));
        }
        if unsaved.layout {
            ctl.as_mut().save_layout(json(&self.saved_layout));
        }
    }
}
