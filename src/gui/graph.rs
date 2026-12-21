pub mod added;
pub mod cards;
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
pub mod redraw;
pub mod selection;
pub mod subgraphs;
pub mod types;
pub mod viewport;
pub mod widget;
pub mod wires;

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Deref;
use std::sync::Arc;
use std::time::{Duration, Instant};

use iced::keyboard::Modifiers;
use iced::mouse;
use crate::gui::Cache;
use iced::{Color, Point, Rectangle, Vector};

use pen::Ink;

use self::added::AddedNode;
use self::flow::FlowStyle;
use self::input::{Buttons, WheelBurst};
use self::meters::{DockFrame, MeterFrame};
use self::nodes::{LocalMute, LocalVolume, VolumePending};
use self::subgraphs::{PathEntry, SubgraphDialogRequest, Viewport};
use self::types::{
    BlockGeom, BlockedPair, Button, DeviceProfile, InsertPreview, LinkSig, NodeData, PortPos, PresetInfo, VolKind,
};
use self::viewport::{Cue, EdgeMarker, ScrollBar, CUE_TICK};
use super::screen::Cx;
use super::theme::Colors;
use super::backend::board::Board;
use super::backend::landing::{Aim, Drag, Reach, SnapLine, SnapPreview};
use super::backend::planner::Ground;
use super::backend::routing::{Job, Routes};
use super::backend::desk::Delete;
use super::backend::desk::{ProfileSwitch, View};

pub use self::input::GraphEvent;

pub const LINK_HIT_PX: f32 = 10.0;
pub const TOAST_SHOW: Duration = Duration::from_millis(3500);
pub const TOAST_FADE: Duration = Duration::from_millis(150);
pub const VIEWPORT_SAVE: Duration = Duration::from_millis(500);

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Held {
    pub place: Point,
    pub drops: u32,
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
    pub board: Board,
    pub held: BTreeMap<u32, Held>,
    pub told_view: Option<View>,
    pub colors: Colors,
    pub bounds: Rectangle,

    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
    pub viewport_loaded: bool,
    pub initial_view_checked: bool,
    pub viewport_snapshot: (f32, f32, f32),
    pub viewport_save_at: Option<Instant>,
    pub fit_later: bool,

    pub blocked_pairs: Vec<BlockedPair>,
    pub block_geom: Vec<BlockGeom>,
    pub preset_info: HashMap<u32, PresetInfo>,
    pub search_text: String,

    pub port_positions: BTreeMap<u32, PortPos>,
    pub mixer_open: bool,

    pub drag_node_id: Option<u32>,
    pub drag: Drag,
    drag_turn: u64,
    drag_changed: bool,
    ground: Ground,
    ground_changed: bool,
    pub active_snap_lines: Vec<SnapLine>,

    pub connect_from_port_id: Option<u32>,
    pub connect_from_dir: String,
    pub connect_blocking: bool,
    pub connect_press: Point,
    pub connect_mouse: Point,
    pub reach: Reach,
    pub aim: Aim,
    pub connect_hover_port_id: Option<u32>,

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
    pub added_nodes: BTreeMap<u32, AddedNode>,
    pub template_subgraph_id: String,
    pub insert_preview: Option<InsertPreview>,
    pub insert_asked: Option<(u32, u32)>,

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

    pub current_subgraph_name: String,
    pub subgraph_path: Vec<PathEntry>,
    pub main_viewport: Option<Viewport>,
    pub fit_after_refresh: bool,
    pub group_anchor: Option<Point>,

    pub meter_frames: BTreeMap<u32, MeterFrame>,
    pub meter_levels: Arc<meters::LiveLevels>,
    pub meter_speed: String,
    pub dock_bar_ids: Vec<String>,
    pub dock_bar_frames: BTreeMap<String, DockFrame>,
    pub snap_redirect: HashMap<u32, u32>,
    pub bypass_links: HashSet<u32>,
    pub snap_preview: Option<SnapPreview>,

    pub wire_style: String,
    pub gradient_wires: bool,
    pub routes: Routes,
    pub route_job: Option<Job>,
    pub asked_routes: Option<Job>,
    pub drag_wires: Vec<paint::DragWire>,
    pub flow_paths: Vec<flow::FlowPath>,

    pub node_cues: BTreeMap<u32, Cue>,
    pub cue_quiet: bool,
    pub cue_quiet_at: Option<Instant>,
    pub cue_running: bool,
    pub cue_tick_at: Option<Instant>,
    pub edge_markers: Vec<EdgeMarker>,

    pub delete_plan: Option<Delete>,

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

impl Deref for GraphView {
    type Target = Board;

    fn deref(&self) -> &Board {
        &self.board
    }
}

impl GraphView {
    pub fn new(colors: Colors) -> Self {
        let now = Instant::now();
        Self {
            board: Board::default(),
            held: BTreeMap::new(),
            told_view: None,
            colors,
            bounds: Rectangle::default(),
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            viewport_loaded: false,
            initial_view_checked: false,
            viewport_snapshot: (0.0, 0.0, 1.0),
            viewport_save_at: None,
            fit_later: false,
            blocked_pairs: Vec::new(),
            block_geom: Vec::new(),
            preset_info: HashMap::new(),
            search_text: String::new(),
            port_positions: BTreeMap::new(),
            mixer_open: false,
            drag_node_id: None,
            drag: Drag::default(),
            drag_turn: 0,
            drag_changed: false,
            ground: Ground::default(),
            ground_changed: false,
            active_snap_lines: Vec::new(),
            connect_from_port_id: None,
            connect_from_dir: String::new(),
            connect_blocking: false,
            connect_press: Point::ORIGIN,
            connect_mouse: Point::ORIGIN,
            reach: Reach::default(),
            aim: Aim::default(),
            connect_hover_port_id: None,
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
            added_nodes: BTreeMap::new(),
            template_subgraph_id: String::new(),
            insert_preview: None,
            insert_asked: None,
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
            current_subgraph_name: String::new(),
            subgraph_path: Vec::new(),
            main_viewport: None,
            fit_after_refresh: false,
            group_anchor: None,
            meter_frames: BTreeMap::new(),
            meter_levels: Arc::default(),
            meter_speed: "slow".into(),
            dock_bar_ids: Vec::new(),
            dock_bar_frames: BTreeMap::new(),
            snap_redirect: HashMap::new(),
            bypass_links: HashSet::new(),
            snap_preview: None,
            wire_style: "bezier".into(),
            gradient_wires: false,
            routes: Routes::default(),
            route_job: None,
            asked_routes: None,
            drag_wires: Vec::new(),
            flow_paths: Vec::new(),
            node_cues: BTreeMap::new(),
            cue_quiet: true,
            cue_quiet_at: Some(now + viewport::CUE_QUIET),
            cue_running: false,
            cue_tick_at: None,
            edge_markers: Vec::new(),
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
    }

    pub fn set_grid_size_pref(&mut self, px: f32, cx: &mut Cx) {
        cx.ctl().set_preference("grid_size_px".into(), format_px(px));
    }

    pub fn set_node_spacing_pref(&mut self, px: f32, cx: &mut Cx) {
        cx.ctl().set_preference("node_spacing_px".into(), format_px(px));
        self.show_toast(format!(
            "Graph density: {} ({} px between nodes). It applies to new nodes and to Auto layout; use Re-space now to apply it to the whole graph.",
            density_name(px),
            format_px(px)
        ));
    }

    pub fn set_card_row_pref(&mut self, px: f32, cx: &mut Cx) {
        cx.ctl().desk(move |desk, _| desk.pick_card_size(px, card_name(px), &format_px(px)));
        cx.ctl().set_preference("card_row_px".into(), format_px(px));
    }

    pub fn auto_layout(&mut self, include_pinned: bool, cx: &mut Cx) {
        cx.ctl().desk(move |desk, ctl| desk.auto_layout(include_pinned, ctl));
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

    pub fn prepare_profile_menu(&mut self, device_id: u32) -> bool {
        let Some(dev) = self.audio_devices.iter().find(|d| d.id == device_id).cloned() else {
            return false;
        };
        self.profile_menu_device_id = Some(dev.id);
        self.profile_menu_name = dev.name;
        self.profile_menu_current = dev.current.unwrap_or(-1);
        self.profile_menu_profiles = dev.profiles;
        true
    }

    pub fn open_node_profile_menu(&mut self, n: &NodeData) {
        let Some(pos) = self.node_positions.get(&n.id).copied() else {
            return;
        };
        let Some(device_id) = n.device_id else {
            return;
        };
        if !self.prepare_profile_menu(device_id) {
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
        let switch = ProfileSwitch {
            id: device_id,
            index: profile.index,
            name: self.profile_menu_name.clone(),
            label: profile.description.clone(),
        };
        cx.ctl().desk(move |desk, ctl| desk.switch_profile(switch, ctl));
    }

    pub fn toggle_mixer(&mut self) {
        self.mixer_open = !self.mixer_open;
    }

    fn save_viewport_now(&mut self, cx: &mut Cx) {
        self.viewport_save_at = None;
        self.save_view_of(&self.current_subgraph, cx);
        self.tell_view(cx);
    }

    fn save_view_of(&self, subgraph: &str, cx: &mut Cx) {
        let vp = serde_json::json!({ "panX": self.pan_x, "panY": self.pan_y, "zoom": self.zoom }).to_string();
        if subgraph.is_empty() {
            cx.ctl().save_viewport(vp);
        } else {
            cx.ctl().save_subgraph_view_state(subgraph.to_string(), vp);
        }
    }

    fn tell_view(&mut self, cx: &mut Cx) {
        let (low, high) = (self.to_canvas(0.0, 0.0), self.to_canvas(self.width(), self.height()));
        let view = View { left: low.x, top: low.y, right: high.x, bottom: high.y, zoom: self.zoom };
        if self.width() > 0.0 && self.height() > 0.0 && self.told_view != Some(view) {
            self.told_view = Some(view);
            cx.ctl().desk(move |desk, _| desk.look_from(view));
        }
    }

    pub fn session_changing(&mut self, cx: &mut Cx) {
        if self.viewport_save_at.is_some() {
            self.save_viewport_now(cx);
        }
        cx.ctl().desk(|desk, _| desk.settle_nudge());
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
            self.cue_quiet_at,
            self.name_tip_at,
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
