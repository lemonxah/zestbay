pub mod added;
pub mod data;
pub mod flow;
pub mod gestures;
pub mod hit;
pub mod history;
pub mod input;
pub mod meters;
pub mod nodes;
pub mod paint;
pub mod pen;
pub mod placement;
pub mod redraw;
pub mod selection;
pub mod subgraphs;
pub mod types;
pub mod viewport;
pub mod widget;
pub mod wires;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::time::{Duration, Instant};

use iced::keyboard::Modifiers;
use iced::mouse;
use crate::gui::Cache;
use iced::{Color, Point, Rectangle, Vector};

use pen::Ink;

use self::added::AddedNode;
use self::flow::FlowStyle;
use self::history::HistoryEntry;
use self::input::{Buttons, WheelBurst};
use self::meters::{DockFrame, MeterFrame, MeterJob, SnapPreview};
use self::nodes::{LocalMute, LocalVolume, VolumePending};
use self::placement::SnapLine;
use self::selection::DeletePlan;
use self::subgraphs::{PathEntry, SubgraphDialogRequest, Viewport};
use self::types::{
    AudioDevice, BlockGeom, BlockedPair, Button, DeviceProfile, InsertPreview, LinkData, LinkSig, NodeData,
    NodeLayout, PortData, PortPos, PresetInfo, SortedPorts, VolKind, WireId,
};
use self::viewport::{Cue, EdgeMarker, ScrollBar, CUE_TICK};
use self::wires::{Obstacle, Route};
use super::screen::Cx;
use super::theme::{Colors, Metrics};

pub use self::input::GraphEvent;

pub const LINK_HIT_PX: f32 = 10.0;
pub const TOAST_SHOW: Duration = Duration::from_millis(3500);
pub const TOAST_FADE: Duration = Duration::from_millis(150);
pub const VIEWPORT_SAVE: Duration = Duration::from_millis(500);
pub const PROFILE_CHECK: Duration = Duration::from_millis(3000);
pub const DEVICE_RESET: Duration = Duration::from_millis(800);

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ConnectPair {
    pub from: u32,
    pub to: u32,
    pub blocked: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tip {
    pub text: String,
    pub at: Point,
    pub since: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Toast {
    pub text: String,
    pub at: Instant,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProfileSwitch {
    pub id: u32,
    pub index: i32,
    pub name: String,
    pub label: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ContextRequest {
    Node { node_id: u32, at: Point },
    Port { node_id: u32, port_id: u32, at: Point },
    Link { link_ids: Vec<u32>, at: Point },
    Block { at: Point },
    Canvas { at: Point },
    Profile { device_id: u32, at: Point },
    Preset { node_id: u32, at: Point },
    PresetSave { node_id: u32, selected_name: String },
    DeleteSelection,
    SubgraphDialog(SubgraphDialogRequest),
    VdevDialog { vdev_id: String, name: String, channels: u32, kind_index: usize },
}

pub struct GraphView {
    pub colors: Colors,
    pub metrics: Metrics,
    pub bounds: Rectangle,

    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub viewport_loaded: bool,
    pub initial_view_checked: bool,
    pub viewport_snapshot: (f32, f32, f32),
    pub viewport_save_at: Option<Instant>,
    pub fit_later: bool,

    pub nodes: Vec<NodeData>,
    pub links: Vec<LinkData>,
    pub node_index: HashMap<u32, usize>,
    pub ports_by_node: HashMap<u32, Vec<PortData>>,
    pub sorted_ports_by_node: HashMap<u32, SortedPorts>,
    pub port_owner: HashMap<u32, u32>,
    pub port_media_types: HashMap<u32, String>,
    pub connected_ports: HashSet<u32>,
    pub node_layouts: HashMap<u32, NodeLayout>,
    pub node_heights: HashMap<u32, f32>,
    pub node_widths: HashMap<u32, f32>,
    pub widths_dirty: bool,
    pub expanded_nodes: HashSet<String>,
    pub unique_key_by_id: HashMap<u32, String>,
    pub blocked_pairs: Vec<BlockedPair>,
    pub block_geom: Vec<BlockGeom>,
    pub audio_devices: Vec<AudioDevice>,
    pub preset_info: HashMap<u32, PresetInfo>,
    pub default_node_key: String,
    pub search_text: String,

    pub node_positions: HashMap<u32, Point>,
    pub port_positions: BTreeMap<u32, PortPos>,
    pub saved_layout: BTreeMap<String, [f32; 2]>,
    pub layout_loaded: bool,
    pub hidden_nodes: BTreeSet<String>,
    pub hidden_loaded: bool,
    pub pinned_nodes: BTreeSet<String>,
    pub pinned_loaded: bool,
    pub node_styles: BTreeMap<String, serde_json::Map<String, serde_json::Value>>,
    pub node_styles_loaded: bool,
    pub mixer_open: bool,

    pub drag_node_id: Option<u32>,
    pub drag_offset: Point,
    pub drag_start_pos: Option<Point>,
    pub awaiting_link_placement: BTreeSet<u32>,
    pub auto_placed: BTreeSet<u32>,
    pub placed_key_by_id: HashMap<u32, String>,
    pub placed_base_by_id: HashMap<u32, String>,
    pub appeared_at: HashMap<u32, (Instant, u64)>,
    pub refresh_seq: u64,
    pub settle_window_ms: u64,
    pub node_spacing: f32,
    pub card_row: f32,
    pub density_moved: usize,
    pub snap_gap: f32,
    pub snap_to_grid: bool,
    pub grid_size: f32,
    pub node_max_width: f32,
    pub active_snap_lines: Vec<SnapLine>,
    pub defer_save_depth: u32,
    pub pending_layout_json: Option<String>,
    pub pending_pinned_json: Option<String>,

    pub connect_from_port_id: Option<u32>,
    pub connect_from_dir: String,
    pub connect_blocking: bool,
    pub connect_press: Point,
    pub connect_mouse: Point,
    pub connect_all_count: usize,
    pub connect_all_pairs: Vec<ConnectPair>,
    pub connect_hover_port_id: Option<u32>,
    pub connect_target_blocked: bool,

    pub volume_drag_node_id: Option<u32>,
    pub volume_drag_kind: VolKind,
    pub local_volume: HashMap<(VolKind, u32), LocalVolume>,
    pub local_mute: HashMap<(VolKind, u32), LocalMute>,
    pub volume_pending: Option<VolumePending>,
    pub volume_sent_at: Option<Instant>,
    pub volume_flush_at: Option<Instant>,
    pub volume_db: bool,
    pub volume_step_percent: i32,
    pub volume_step_db: i32,
    pub local_bypass_state: HashMap<u32, bool>,
    pub local_enabled_state: HashMap<u32, bool>,

    pub selected_nodes: BTreeMap<u32, String>,
    pub selected_links: BTreeMap<u32, LinkSig>,
    pub selected_blocks: BTreeMap<String, BlockedPair>,
    pub select_dragging: bool,
    pub select_start: Point,
    pub select_end: Point,
    pub select_additive: bool,
    pub select_base_nodes: BTreeMap<u32, String>,
    pub select_base_links: BTreeMap<u32, LinkSig>,
    pub group_dragging: bool,
    pub group_drag_origin: Point,
    pub group_drag_start: BTreeMap<u32, Point>,

    pub wheel_mode: String,
    pub wheel_burst: Option<WheelBurst>,
    pub drag_action: String,
    pub grab_panning: bool,
    pub grab_moved: bool,
    pub hover_empty: bool,
    pub space_held: bool,
    pub shift_held: bool,
    pub space_panning: bool,
    pub middle_panning: bool,
    pub modifiers: Modifiers,
    pub buttons: Buttons,
    pub pointer: Point,
    pub last: Point,
    pub press: Point,
    pub cursor: mouse::Interaction,

    pub hovered_port_id: Option<u32>,
    pub hovered_link_id: Option<u32>,
    pub hovered_node_id: Option<u32>,
    pub hovered_button: Option<(u32, Button)>,
    pub hovered_block_key: String,
    pub name_truncated: HashMap<u32, bool>,
    pub pin_tip: Option<Tip>,
    pub name_tip: Option<Tip>,
    pub name_tip_at: Option<Instant>,
    pub toast: Option<Toast>,
    pub show_shortcuts: bool,
    pub auto_layout_all_dialog: bool,

    pub context_request: Option<ContextRequest>,
    pub context_node_id: Option<u32>,
    pub context_port_id: Option<u32>,
    pub context_node: Option<NodeData>,
    pub context_link_ids: Vec<u32>,
    pub context_block: Option<BlockGeom>,
    pub context_canvas_pos: Option<Point>,
    pub pending_plugin_position: Option<Point>,
    pub awaited_plugins: HashMap<String, Point>,
    pub added_nodes: BTreeMap<u32, AddedNode>,
    pub template_subgraph_id: String,
    pub insert_preview: Option<InsertPreview>,

    pub preset_menu_node_id: Option<u32>,
    pub preset_menu_names: Vec<String>,
    pub preset_menu_selected: String,
    pub preset_menu_default: String,
    pub preset_menu_changes: Vec<String>,
    pub preset_save_node_id: Option<u32>,
    pub preset_save_names: Vec<String>,

    pub profile_menu_device_id: Option<u32>,
    pub profile_menu_name: String,
    pub profile_menu_profiles: Vec<DeviceProfile>,
    pub profile_menu_current: i32,
    pub profile_switch: Option<ProfileSwitch>,
    pub profile_check_at: Option<Instant>,
    pub device_reset: Option<(u32, i32)>,
    pub device_reset_at: Option<Instant>,

    pub current_subgraph: String,
    pub current_subgraph_name: String,
    pub subgraph_path: Vec<PathEntry>,
    pub main_viewport: Option<Viewport>,
    pub fit_after_refresh: bool,
    pub group_anchor: Option<Point>,

    pub meter_node_ids: Vec<u32>,
    pub meter_frames: BTreeMap<u32, MeterFrame>,
    pub meter_levels: HashMap<u32, Vec<f32>>,
    pub docked_meters: BTreeMap<String, String>,
    pub dock_bar_ids: Vec<String>,
    pub dock_bar_frames: BTreeMap<String, DockFrame>,
    pub snap_redirect: HashMap<u32, u32>,
    pub bypass_links: HashSet<u32>,
    pub snap_seen_anchored: HashSet<String>,
    pub snap_suspended: HashSet<String>,
    pub snap_unanchored_since: HashMap<String, Instant>,
    pub removed_meter_keys: HashMap<String, Instant>,
    pub snap_preview: Option<SnapPreview>,
    pub pending_meter_attach: Vec<MeterJob>,
    pub meter_key_alias: HashMap<String, String>,
    pub orphan_at: Option<Instant>,

    pub wire_style: String,
    pub gradient_wires: bool,
    pub wire_lanes: HashMap<u32, f32>,
    pub wire_routes: HashMap<WireId, Route>,
    pub wire_obstacle_cache: Vec<Obstacle>,
    pub drag_wires: Vec<paint::DragWire>,
    pub flow_paths: Vec<flow::FlowPath>,

    pub node_cues: BTreeMap<u32, Cue>,
    pub cue_quiet: bool,
    pub cue_quiet_at: Option<Instant>,
    pub cue_running: bool,
    pub cue_tick_at: Option<Instant>,
    pub edge_markers: Vec<EdgeMarker>,

    pub undo_stack: Vec<HistoryEntry>,
    pub redo_stack: Vec<HistoryEntry>,
    pub nudge_entry: Option<HistoryEntry>,
    pub nudge_at: Option<Instant>,
    pub delete_plan: Option<DeletePlan>,

    pub h_scroll: ScrollBar,
    pub v_scroll: ScrollBar,

    pub flow: bool,
    pub flow_allowed: bool,
    pub redraws: redraw::Redraws,
    pub flow_style: FlowStyle,
    pub flow_started: Instant,
    pub flowing: HashSet<u32>,
    pub flow_levels: HashMap<u32, f32>,
    pub flow_stepped: Option<Instant>,

    dirty: Cell<bool>,
    base_cache: RefCell<Cache>,
    cached_for_cpu: Cell<bool>,
    node_caches: RefCell<HashMap<u32, Ink>>,
    grid_cache: RefCell<Cache>,
    grid_look: Cell<Option<(f32, f32, Color)>>,
    pixel_scale: Cell<Option<f32>>,
    pan_left: Vector,
}

impl GraphView {
    pub fn new(colors: Colors) -> Self {
        let card_row = 22.0;
        let node_max_width = 320.0;
        let now = Instant::now();
        Self {
            colors,
            metrics: Metrics::new(card_row, node_max_width),
            bounds: Rectangle::default(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            viewport_loaded: false,
            initial_view_checked: false,
            viewport_snapshot: (0.0, 0.0, 1.0),
            viewport_save_at: None,
            fit_later: false,
            nodes: Vec::new(),
            links: Vec::new(),
            node_index: HashMap::new(),
            ports_by_node: HashMap::new(),
            sorted_ports_by_node: HashMap::new(),
            port_owner: HashMap::new(),
            port_media_types: HashMap::new(),
            connected_ports: HashSet::new(),
            node_layouts: HashMap::new(),
            node_heights: HashMap::new(),
            node_widths: HashMap::new(),
            widths_dirty: true,
            expanded_nodes: HashSet::new(),
            unique_key_by_id: HashMap::new(),
            blocked_pairs: Vec::new(),
            block_geom: Vec::new(),
            audio_devices: Vec::new(),
            preset_info: HashMap::new(),
            default_node_key: String::new(),
            search_text: String::new(),
            node_positions: HashMap::new(),
            port_positions: BTreeMap::new(),
            saved_layout: BTreeMap::new(),
            layout_loaded: false,
            hidden_nodes: BTreeSet::new(),
            hidden_loaded: false,
            pinned_nodes: BTreeSet::new(),
            pinned_loaded: false,
            node_styles: BTreeMap::new(),
            node_styles_loaded: false,
            mixer_open: false,
            drag_node_id: None,
            drag_offset: Point::ORIGIN,
            drag_start_pos: None,
            awaiting_link_placement: BTreeSet::new(),
            auto_placed: BTreeSet::new(),
            placed_key_by_id: HashMap::new(),
            placed_base_by_id: HashMap::new(),
            appeared_at: HashMap::new(),
            refresh_seq: 0,
            settle_window_ms: 8000,
            node_spacing: 20.0,
            card_row,
            density_moved: 0,
            snap_gap: 10.0,
            snap_to_grid: true,
            grid_size: 24.0,
            node_max_width,
            active_snap_lines: Vec::new(),
            defer_save_depth: 0,
            pending_layout_json: None,
            pending_pinned_json: None,
            connect_from_port_id: None,
            connect_from_dir: String::new(),
            connect_blocking: false,
            connect_press: Point::ORIGIN,
            connect_mouse: Point::ORIGIN,
            connect_all_count: 0,
            connect_all_pairs: Vec::new(),
            connect_hover_port_id: None,
            connect_target_blocked: false,
            volume_drag_node_id: None,
            volume_drag_kind: VolKind::Pw,
            local_volume: HashMap::new(),
            local_mute: HashMap::new(),
            volume_pending: None,
            volume_sent_at: None,
            volume_flush_at: None,
            volume_db: false,
            volume_step_percent: 5,
            volume_step_db: 2,
            local_bypass_state: HashMap::new(),
            local_enabled_state: HashMap::new(),
            selected_nodes: BTreeMap::new(),
            selected_links: BTreeMap::new(),
            selected_blocks: BTreeMap::new(),
            select_dragging: false,
            select_start: Point::ORIGIN,
            select_end: Point::ORIGIN,
            select_additive: false,
            select_base_nodes: BTreeMap::new(),
            select_base_links: BTreeMap::new(),
            group_dragging: false,
            group_drag_origin: Point::ORIGIN,
            group_drag_start: BTreeMap::new(),
            wheel_mode: "zoom".into(),
            wheel_burst: None,
            drag_action: "pan".into(),
            grab_panning: false,
            grab_moved: false,
            hover_empty: false,
            space_held: false,
            shift_held: false,
            space_panning: false,
            middle_panning: false,
            modifiers: Modifiers::default(),
            buttons: Buttons::default(),
            pointer: Point::ORIGIN,
            last: Point::ORIGIN,
            press: Point::ORIGIN,
            cursor: mouse::Interaction::Idle,
            hovered_port_id: None,
            hovered_link_id: None,
            hovered_node_id: None,
            hovered_button: None,
            hovered_block_key: String::new(),
            name_truncated: HashMap::new(),
            pin_tip: None,
            name_tip: None,
            name_tip_at: None,
            toast: None,
            show_shortcuts: false,
            auto_layout_all_dialog: false,
            context_request: None,
            context_node_id: None,
            context_port_id: None,
            context_node: None,
            context_link_ids: Vec::new(),
            context_block: None,
            context_canvas_pos: None,
            pending_plugin_position: None,
            awaited_plugins: HashMap::new(),
            added_nodes: BTreeMap::new(),
            template_subgraph_id: String::new(),
            insert_preview: None,
            preset_menu_node_id: None,
            preset_menu_names: Vec::new(),
            preset_menu_selected: String::new(),
            preset_menu_default: String::new(),
            preset_menu_changes: Vec::new(),
            preset_save_node_id: None,
            preset_save_names: Vec::new(),
            profile_menu_device_id: None,
            profile_menu_name: String::new(),
            profile_menu_profiles: Vec::new(),
            profile_menu_current: -1,
            profile_switch: None,
            profile_check_at: None,
            device_reset: None,
            device_reset_at: None,
            current_subgraph: String::new(),
            current_subgraph_name: String::new(),
            subgraph_path: Vec::new(),
            main_viewport: None,
            fit_after_refresh: false,
            group_anchor: None,
            meter_node_ids: Vec::new(),
            meter_frames: BTreeMap::new(),
            meter_levels: HashMap::new(),
            docked_meters: BTreeMap::new(),
            dock_bar_ids: Vec::new(),
            dock_bar_frames: BTreeMap::new(),
            snap_redirect: HashMap::new(),
            bypass_links: HashSet::new(),
            snap_seen_anchored: HashSet::new(),
            snap_suspended: HashSet::new(),
            snap_unanchored_since: HashMap::new(),
            removed_meter_keys: HashMap::new(),
            snap_preview: None,
            pending_meter_attach: Vec::new(),
            meter_key_alias: HashMap::new(),
            orphan_at: None,
            wire_style: "bezier".into(),
            gradient_wires: false,
            wire_lanes: HashMap::new(),
            wire_routes: HashMap::new(),
            wire_obstacle_cache: Vec::new(),
            drag_wires: Vec::new(),
            flow_paths: Vec::new(),
            node_cues: BTreeMap::new(),
            cue_quiet: true,
            cue_quiet_at: Some(now + viewport::CUE_QUIET),
            cue_running: false,
            cue_tick_at: None,
            edge_markers: Vec::new(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            nudge_entry: None,
            nudge_at: None,
            delete_plan: None,
            h_scroll: ScrollBar { size: 1.0, range_len: 1.0, ..ScrollBar::default() },
            v_scroll: ScrollBar { size: 1.0, range_len: 1.0, ..ScrollBar::default() },
            flow: false,
            flow_allowed: !crate::renderer::on_cpu(),
            redraws: redraw::Redraws::default(),
            flow_style: FlowStyle::Plasma,
            flow_started: now,
            flowing: HashSet::new(),
            flow_levels: HashMap::new(),
            flow_stepped: None,
            dirty: Cell::new(true),
            base_cache: RefCell::default(),
            cached_for_cpu: Cell::new(false),
            node_caches: RefCell::new(HashMap::new()),
            grid_cache: RefCell::default(),
            grid_look: Cell::new(None),
            pixel_scale: Cell::new(None),
            pan_left: Vector::new(0.0, 0.0),
        }
    }

    pub fn port_radius(&self) -> f32 {
        self.metrics.node_pin / 2.0
    }

    pub fn width(&self) -> f32 {
        self.bounds.width
    }

    pub fn height(&self) -> f32 {
        self.bounds.height
    }

    pub fn window_point(&self, p: Point) -> Point {
        Point::new(self.bounds.x + p.x, self.bounds.y + p.y)
    }

    pub fn request_paint(&self) {
        self.dirty.set(true);
        self.forget_drawings();
    }

    fn forget_drawings(&self) {
        self.base_cache.borrow().clear();
        for ink in self.node_caches.borrow().values() {
            ink.shapes.clear();
        }
    }

    pub fn cards_moved(&self) {
        self.dirty.set(true);
        self.base_cache.borrow().clear();
    }

    pub(crate) fn drawn_on_cpu(&self) -> bool {
        self.cached_for_cpu.get()
    }

    pub fn repaint_nodes(&self, ids: impl IntoIterator<Item = u32>) {
        let caches = self.node_caches.borrow();
        for ink in ids.into_iter().filter_map(|id| caches.get(&id)) {
            ink.shapes.clear();
        }
    }

    pub fn repaint_wires(&self) {
        self.base_cache.borrow().clear();
    }

    fn settle_pan(&mut self) {
        let Some(scale) = self.pixel_scale.get().filter(|_| self.cached_for_cpu.get()) else {
            return;
        };
        let exact = Vector::new(self.pan_x, self.pan_y) + self.pan_left;
        self.pan_x = (exact.x * scale).round() / scale;
        self.pan_y = (exact.y * scale).round() / scale;
        self.pan_left = exact - Vector::new(self.pan_x, self.pan_y);
    }

    pub fn set_colors(&mut self, colors: Colors) {
        self.colors = colors;
        self.widths_dirty = true;
        self.request_paint();
    }

    pub fn set_card_row(&mut self, card_row: f32, cx: &mut Cx) {
        let card_row = card_row.round();
        if card_row == self.card_row {
            return;
        }
        self.card_row = card_row;
        self.metrics = Metrics::new(card_row, self.node_max_width);
        self.apply_density(cx);
    }

    pub fn set_node_max_width(&mut self, width: f32, cx: &mut Cx) {
        let width = width.round();
        if width == self.node_max_width {
            return;
        }
        self.node_max_width = width;
        self.metrics = Metrics::new(self.card_row, width);
        self.widths_dirty = true;
        self.apply_density(cx);
        self.request_paint();
    }

    pub fn set_snap_to_grid(&mut self, on: bool, cx: &mut Cx) {
        if on == self.snap_to_grid {
            return;
        }
        self.snap_to_grid = on;
        if on {
            self.align_all_to_grid(cx);
        }
    }

    pub fn set_grid_size(&mut self, px: f32, cx: &mut Cx) {
        if px == self.grid_size {
            return;
        }
        self.grid_size = px;
        if self.snap_to_grid {
            self.align_all_to_grid(cx);
        }
        self.request_paint();
    }

    pub fn set_gradient_wires(&mut self, on: bool) {
        self.gradient_wires = on;
        self.request_paint();
    }

    pub fn set_volume_db(&mut self, on: bool) {
        self.volume_db = on;
        self.request_paint();
    }

    pub fn set_wheel_mode_pref(&mut self, mode: &str, cx: &mut Cx) {
        if self.wheel_mode == mode {
            return;
        }
        cx.ctl().set_preference("wheel_mode".into(), mode.into());
        self.wheel_mode = mode.into();
        self.show_toast(if mode == "pan" {
            "Scroll wheel pans. Ctrl+scroll zooms."
        } else {
            "Scroll wheel zooms. Ctrl+scroll pans. Touchpad scrolling and sideways scrolling always pan."
        });
    }

    pub fn set_snap_to_grid_pref(&mut self, on: bool, cx: &mut Cx) {
        cx.ctl().set_preference("snap_to_grid".into(), on.to_string());
        self.set_snap_to_grid(on, cx);
    }

    pub fn set_grid_size_pref(&mut self, px: f32, cx: &mut Cx) {
        cx.ctl().set_preference("grid_size_px".into(), format_px(px));
        self.set_grid_size(px, cx);
    }

    pub fn set_node_spacing_pref(&mut self, px: f32, cx: &mut Cx) {
        cx.ctl().set_preference("node_spacing_px".into(), format_px(px));
        self.node_spacing = px;
        self.show_toast(format!(
            "Graph density: {} ({} px between nodes). It applies to new nodes and to Auto layout; use Re-space now to apply it to the whole graph.",
            density_name(px),
            format_px(px)
        ));
    }

    pub fn set_card_row_pref(&mut self, px: f32, cx: &mut Cx) {
        cx.ctl().set_preference("card_row_px".into(), format_px(px));
        self.set_card_row(px, cx);
        let moved = self.density_moved;
        let tail = if moved > 0 {
            format!("; {moved} {} moved apart (Ctrl+Z undoes)", if moved == 1 { "node" } else { "nodes" })
        } else {
            String::new()
        };
        self.show_toast(format!(
            "Card density: {} ({} px rows). Cards resized{tail}. Use Re-space now or Auto layout to tidy the rest.",
            card_name(px),
            format_px(px)
        ));
    }

    pub fn add_plugin_at_center(&mut self, cx: &mut Cx) {
        let center = self.to_canvas(self.width() / 2.0, self.height() / 2.0);
        self.pending_plugin_position = Some(center);
        cx.act(super::screen::Action::Open(super::screen::Window::PluginBrowser));
    }

    pub fn open_plugin_browser(&mut self, cx: &mut Cx) {
        cx.act(super::screen::Action::Open(super::screen::Window::PluginBrowser));
    }

    pub fn open_plugin_params(&mut self, node_id: u32, cx: &mut Cx) {
        cx.act(super::screen::Action::OpenPluginParams(node_id));
    }

    pub fn set_search_text(&mut self, text: impl Into<String>) {
        self.search_text = text.into();
        self.request_paint();
    }

    pub fn set_wire_style(&mut self, style: impl Into<String>) {
        self.wire_style = style.into();
        self.request_paint();
    }

    pub fn set_flow(&mut self, on: bool) {
        self.flow = on && self.flow_allowed;
        self.flow_paths = self.compute_flow_paths();
        self.request_paint();
    }

    pub fn set_flow_pref(&mut self, on: bool, cx: &mut Cx) {
        if !self.flow_allowed {
            self.show_toast("Moving sound is only shown with the GPU renderer");
            return;
        }
        cx.ctl().set_preference("flow".into(), on.to_string());
        self.set_flow(on);
    }

    pub fn set_flow_style_pref(&mut self, style: FlowStyle, cx: &mut Cx) {
        if self.flow_allowed {
            cx.ctl().set_preference("flow_style".into(), style.key().into());
            self.flow_style = style;
        }
        self.set_flow_pref(true, cx);
    }

    pub fn take_context_request(&mut self) -> Option<ContextRequest> {
        self.context_request.take()
    }

    pub fn context_is_subgraph(&self) -> bool {
        self.context_node.as_ref().is_some_and(|n| n.kind == "Subgraph")
    }

    pub fn context_is_vdev(&self) -> bool {
        self.context_node.as_ref().is_some_and(|n| n.vdev_id.as_deref().is_some_and(|v| !v.is_empty()))
    }

    pub fn context_is_plugin(&self) -> bool {
        self.context_node.as_ref().is_some_and(|n| n.kind == "Plugin")
    }

    pub fn context_is_meter(&self) -> bool {
        self.context_node.as_ref().is_some_and(|n| self.is_meter_node(n))
    }

    pub fn context_can_be_default(&self) -> bool {
        self.context_node
            .as_ref()
            .is_some_and(|n| n.kind == "Sink" || n.kind == "Duplex" || n.kind == "Plugin")
    }

    pub fn prepare_profile_menu(&mut self, device_id: u32, cx: &mut Cx) -> bool {
        self.refresh_audio_devices(cx);
        let Some(dev) = self.audio_devices.iter().find(|d| d.id == device_id).cloned() else {
            return false;
        };
        self.profile_menu_device_id = Some(dev.id);
        self.profile_menu_name = dev.name;
        self.profile_menu_current = dev.current.unwrap_or(-1);
        self.profile_menu_profiles = dev.profiles;
        true
    }

    pub fn open_node_profile_menu(&mut self, n: &NodeData, cx: &mut Cx) {
        let Some(pos) = self.node_positions.get(&n.id).copied() else {
            return;
        };
        let Some(device_id) = n.device_id else {
            return;
        };
        if !self.prepare_profile_menu(device_id, cx) {
            return;
        }
        let b = self.profile_rect(n, pos.x, pos.y, self.calculate_node_height(n)).b;
        let sp = self.to_screen(b.x, b.y + b.height);
        self.context_request = Some(ContextRequest::Profile { device_id, at: self.window_point(Point::new(sp.x, sp.y + 2.0)) });
    }

    pub fn select_profile(&mut self, device_id: u32, profile: &DeviceProfile, cx: &mut Cx) {
        if profile.index == self.profile_menu_current {
            return;
        }
        cx.ctl().set_device_profile(device_id, profile.index);
        self.profile_switch = Some(ProfileSwitch {
            id: device_id,
            index: profile.index,
            name: self.profile_menu_name.clone(),
            label: profile.description.clone(),
        });
        self.profile_check_at = Some(Instant::now() + PROFILE_CHECK);
        let text = format!("Switching {} to {}\u{2026}", self.profile_menu_name, profile.description);
        self.show_toast(text);
    }

    fn profile_check(&mut self, cx: &mut Cx) {
        let Some(s) = self.profile_switch.take() else {
            return;
        };
        self.refresh_audio_devices(cx);
        let ok = self.audio_devices.iter().any(|d| d.id == s.id && d.current == Some(s.index));
        if ok {
            self.show_toast(format!("{} is now on {}.", s.name, s.label));
        } else {
            self.show_toast(format!(
                "{} did not switch to {}. The device may not support it while in use; try Reset device or Restart PipeWire.",
                s.name, s.label
            ));
        }
        self.refresh_data(cx);
    }

    pub fn reset_device(&mut self, device_id: u32, cx: &mut Cx) {
        let Some(off) = self.profile_menu_profiles.iter().find(|p| p.name == "off").cloned() else {
            return;
        };
        if self.profile_menu_current < 0 || self.profile_menu_current == off.index {
            return;
        }
        self.device_reset = Some((device_id, self.profile_menu_current));
        cx.ctl().set_device_profile(device_id, off.index);
        self.device_reset_at = Some(Instant::now() + DEVICE_RESET);
        let text = format!("Resetting {}\u{2026}", self.profile_menu_name);
        self.show_toast(text);
    }

    pub fn toggle_mixer(&mut self) {
        self.mixer_open = !self.mixer_open;
    }

    fn save_viewport_now(&mut self, cx: &mut Cx) {
        self.viewport_save_at = None;
        let vp = serde_json::json!({ "panX": self.pan_x, "panY": self.pan_y, "zoom": self.zoom }).to_string();
        if self.current_subgraph.is_empty() {
            cx.ctl().save_viewport(vp);
        } else {
            cx.ctl().save_subgraph_view_state(self.current_subgraph.clone(), vp);
        }
    }

    pub fn session_changing(&mut self, cx: &mut Cx) {
        if self.viewport_save_at.is_some() {
            self.save_viewport_now(cx);
        }
    }

    pub fn flush_viewport_save(&mut self, cx: &mut Cx) {
        self.session_changing(cx);
    }

    pub fn prepare(&mut self) {
        if self.fit_later {
            self.fit_later = false;
            self.fit_to_view();
        }
        let snap = (self.pan_x, self.pan_y, self.zoom);
        if snap != self.viewport_snapshot {
            let zoomed = self.zoom != self.viewport_snapshot.2;
            self.settle_pan();
            self.viewport_snapshot = (self.pan_x, self.pan_y, self.zoom);
            if self.viewport_loaded {
                self.viewport_save_at = Some(Instant::now() + VIEWPORT_SAVE);
            }
            if self.cue_running {
                self.update_cues(Instant::now());
            }
            if zoomed {
                self.forget_drawings();
            }
            if !self.dirty.get() {
                self.follow_view();
                if zoomed {
                    self.flow_paths = self.compute_flow_paths();
                }
            }
        }
        if !self.dirty.get() {
            return;
        }
        self.dirty.set(false);
        self.compute_frame();
    }

    pub fn toast_alpha(&self, now: Instant) -> f32 {
        let Some(t) = &self.toast else {
            return 0.0;
        };
        let e = now.duration_since(t.at);
        if e < TOAST_FADE {
            e.as_secs_f32() / TOAST_FADE.as_secs_f32()
        } else if e < TOAST_SHOW {
            1.0
        } else if e < TOAST_SHOW + TOAST_FADE {
            1.0 - (e - TOAST_SHOW).as_secs_f32() / TOAST_FADE.as_secs_f32()
        } else {
            0.0
        }
    }

    fn cue_pulsing(&self, now: Instant) -> bool {
        self.node_cues
            .iter()
            .any(|(id, c)| now.duration_since(c.t) < viewport::CUE_PULSE && !self.edge_markers.iter().any(|m| m.id == *id))
    }

    pub fn animating(&self, now: Instant) -> bool {
        let toast_fading = self.toast.as_ref().is_some_and(|t| {
            let e = now.duration_since(t.at);
            e < TOAST_FADE || (e >= TOAST_SHOW && e < TOAST_SHOW + TOAST_FADE)
        });
        toast_fading || self.cue_pulsing(now)
    }

    pub fn flow_in_view(&self) -> bool {
        let size = self.bounds.size();
        self.flow_paths.iter().flat_map(|path| &path.pts).any(|p| self.on_screen(*p, size).is_some())
    }

    pub fn next_deadline(&self, now: Instant) -> Option<Instant> {
        let toast = self.toast.as_ref().map(|t| {
            let fade = t.at + TOAST_SHOW;
            if now < fade { fade } else { fade + TOAST_FADE }
        });
        let cues = self.cue_running && self.node_cues.keys().any(|id| !self.is_added(*id));
        [
            self.viewport_save_at,
            self.volume_flush_at,
            self.nudge_at,
            self.orphan_at,
            self.cue_quiet_at,
            self.name_tip_at,
            self.profile_check_at,
            self.device_reset_at,
            toast,
            cues.then(|| self.cue_tick_at.unwrap_or(now)),
            self.pin_tip.as_ref().map(|t| t.since).filter(|since| *since > now),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    pub fn flow_wanted(&self) -> bool {
        self.flow && !self.links.is_empty()
    }

    pub fn meters_active(&self) -> bool {
        !self.meter_node_ids.is_empty()
    }

    fn due(slot: &mut Option<Instant>, now: Instant) -> bool {
        if slot.is_some_and(|t| now >= t) {
            *slot = None;
            true
        } else {
            false
        }
    }

    pub fn tick(&mut self, now: Instant, cx: &mut Cx) {
        if Self::due(&mut self.viewport_save_at, now) {
            self.save_viewport_now(cx);
        }
        if Self::due(&mut self.volume_flush_at, now) {
            self.flush_volume(cx);
        }
        if Self::due(&mut self.nudge_at, now) {
            self.nudge_entry = None;
            self.persist_layout(cx);
        }
        if Self::due(&mut self.orphan_at, now) {
            self.suspend_orphaned_snaps();
        }
        if Self::due(&mut self.cue_quiet_at, now) {
            self.cue_quiet = false;
        }
        if self.cue_running && self.cue_tick_at.is_none_or(|t| now >= t) {
            self.cue_tick_at = Some(now + CUE_TICK);
            self.update_cues(now);
        }
        if !self.cue_running {
            self.cue_tick_at = None;
        }
        if Self::due(&mut self.name_tip_at, now) {
            self.show_name_tip();
        }
        if Self::due(&mut self.profile_check_at, now) {
            self.profile_check(cx);
        }
        if Self::due(&mut self.device_reset_at, now)
            && let Some((id, index)) = self.device_reset.take()
        {
            cx.ctl().set_device_profile(id, index);
        }
        if self.toast.as_ref().is_some_and(|t| now.duration_since(t.at) >= TOAST_SHOW + TOAST_FADE) {
            self.toast = None;
        }
        self.prepare();
    }

    pub(crate) fn cache_for(&self, cpu: bool, scale: Option<f32>) {
        self.pixel_scale.set(scale);
        if self.cached_for_cpu.replace(cpu) != cpu {
            self.base_cache.take();
            self.node_caches.take();
            self.grid_cache.take();
        }
    }

    pub(crate) fn with_base_cache<R>(&self, f: impl FnOnce(&Cache) -> R) -> R {
        f(&self.base_cache.borrow())
    }

    pub(crate) fn with_node_cache<R>(&self, id: u32, f: impl FnOnce(&Ink) -> R) -> R {
        let mut caches = self.node_caches.borrow_mut();
        let cache = caches.entry(id).or_default();
        f(cache)
    }

    pub(crate) fn with_grid_cache<R>(&self, f: impl FnOnce(&Cache) -> R) -> R {
        let look = (self.zoom, self.grid_size, self.colors.grid_dot);
        if self.grid_look.replace(Some(look)) != Some(look) {
            self.grid_cache.borrow().clear();
        }
        f(&self.grid_cache.borrow())
    }

    pub(crate) fn prune_node_caches(&mut self) {
        let live: HashSet<u32> = self.nodes.iter().map(|n| n.id).collect();
        self.node_caches.get_mut().retain(|id, _| live.contains(id));
    }
}

pub const DENSITY_PRESETS: [(&str, f32); 3] = [("Compact", 8.0), ("Normal", 20.0), ("Spacious", 40.0)];
pub const CARD_PRESETS: [(&str, f32); 3] = [("Compact", 18.0), ("Normal", 22.0), ("Spacious", 26.0)];

fn preset_name(presets: &[(&'static str, f32)], px: f32) -> &'static str {
    presets.iter().find(|(_, v)| *v == px.round()).map(|(n, _)| *n).unwrap_or("Custom")
}

pub fn density_name(px: f32) -> &'static str {
    preset_name(&DENSITY_PRESETS, px)
}

pub fn card_name(px: f32) -> &'static str {
    preset_name(&CARD_PRESETS, px)
}

pub fn format_px(px: f32) -> String {
    if px.fract() == 0.0 { format!("{}", px as i64) } else { format!("{px}") }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn density_names_follow_the_presets() {
        assert_eq!(density_name(20.0), "Normal");
        assert_eq!(density_name(13.0), "Custom");
        assert_eq!(card_name(26.0), "Spacious");
        assert_eq!(format_px(24.0), "24");
        assert_eq!(format_px(2.5), "2.5");
    }
}
