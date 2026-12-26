use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use libspa::param::ParamType;
use libspa::utils::dict::DictRef;
use pipewire::{
    context::ContextRc,
    core::CoreRc,
    link::Link as PwLink,
    main_loop::MainLoopRc,
    metadata::{Metadata as PwMetadata, MetadataListener},
    device::{Device as PwDevice, DeviceChangeMask, DeviceListener},
    node::{Node as PwNode, NodeChangeMask, NodeListener},
    permissions::PermissionFlags,
    registry::GlobalObject,
    registry::RegistryRc,
    types::ObjectType,
};

use super::alsa_hw::{AlsaHw, HwControl};
use crate::plugin::host_process::{ChildExit, PluginProcess, RemoteMsg};
use super::mixer;
use super::owned::OwnedNode;
use super::quantum::{ClockSettings, Guard, Timing};
use super::state::GraphState;
use super::types::*;

mod clock;
mod commands;
mod connection;
mod graph;
mod latency;
mod links;
mod midi;
mod ops;
mod plugins;
mod quantum;
mod reload;
mod remote;
mod router;
mod session;
#[cfg(test)]
mod tests;
mod tick;
mod volume;

use graph::*;
use links::*;
use plugins::*;
use remote::*;
use router::*;

type StateEntry = crate::lv2::state::StateEntry;

#[derive(Clone)]
struct MixCtx {
    graph: Arc<GraphState>,
    event_tx: Sender<PwEvent>,
    mixer: Rc<RefCell<mixer::Mixer>>,
    timings: Rc<RefCell<HashMap<ObjectId, Timing>>>,
}

impl MixCtx {
    fn refresh(&self, id: ObjectId) {
        let (title, volume, link_group) = {
            let m = self.mixer.borrow();
            let Some(n) = m.nodes.get(&id) else { return };
            let show = n.has_app
                && crate::pipewire::ENABLE_MEDIA_NAMES.load(std::sync::atomic::Ordering::Relaxed)
                && self.graph.get_node(id).is_some_and(|g| g.is_stream());
            (
                if show { n.title.clone() } else { String::new() },
                m.effective(id).map(|(_, v)| v),
                n.link_group.clone(),
            )
        };
        let named = self.graph.set_node_media_name(id, &title);
        let leveled = self.graph.set_node_volume(id, volume);
        let grouped = self.graph.set_node_link_group(id, link_group);
        if (named || leveled || grouped)
            && let Some(node) = self.graph.get_node(id)
        {
            let _ = self.event_tx.send(PwEvent::NodeChanged(node));
        }
    }

    fn note_timing(&self, id: ObjectId, info: &pipewire::node::NodeInfoRef) {
        let live = matches!(
            info.as_raw().state,
            pipewire::sys::pw_node_state_PW_NODE_STATE_IDLE
                | pipewire::sys::pw_node_state_PW_NODE_STATE_RUNNING
        );
        let running = info.as_raw().state == pipewire::sys::pw_node_state_PW_NODE_STATE_RUNNING;
        self.graph.set_node_running(id, running);
        let mut timings = self.timings.borrow_mut();
        if info.change_mask().contains(NodeChangeMask::PROPS)
            && let Some(props) = info.props()
        {
            timings.insert(id, Timing::read(live, |key| props.prop(key)));
        } else if let Some(timing) = timings.get_mut(&id) {
            timing.live = live;
        }
    }
}
type InstanceMap<V> = RefCell<HashMap<u64, Rc<V>>>;

const RECONNECT_MIN: Duration = Duration::from_secs(1);
const RECONNECT_MAX: Duration = Duration::from_secs(8);
const RELINK_TIMEOUT_RELOAD: Duration = Duration::from_secs(10);
const RELINK_TIMEOUT_RECONNECT: Duration = Duration::from_secs(30);
const MIN_RELOAD_INTERVAL: Duration = Duration::from_secs(5);
const RESTART_LOOP_WINDOW: Duration = Duration::from_secs(10);
const MAX_RAPID_RESTART_RELOADS: u32 = 2;
const PARAM_REPORT_INTERVAL: Duration = Duration::from_millis(100);
const LATENCY_INTERVAL: Duration = Duration::from_millis(100);
const QUANTUM_INTERVAL: Duration = Duration::from_secs(1);
const LINK_REQUEST_GRACE: Duration = Duration::from_secs(1);
const REMOTE_DEATH_WINDOW: Duration = Duration::from_secs(30);
const MAX_REMOTE_DEATHS: usize = 2;
const REMOTE_STATES_TIMEOUT: Duration = Duration::from_secs(2);
const REMOTE_LINK_SNAPSHOT_INTERVAL: Duration = Duration::from_secs(1);
const REMOTE_RECONNECT_DELAY: Duration = Duration::from_secs(2);
const REMOTE_LOST_WINDOW: Duration = Duration::from_secs(60);
const MAX_REMOTE_LOST: usize = 3;
const STATE_SETTLE: Duration = Duration::from_secs(5);
const OVERRUN_LOG_INTERVAL: Duration = Duration::from_secs(10);

enum InternalOp {
    Connect {
        output_port_id: ObjectId,
        input_port_id: ObjectId,
    },
    Disconnect {
        link_id: ObjectId,
        output_port_id: ObjectId,
        input_port_id: ObjectId,
    },
    AddPlugin(Box<AddRequest>),
    RemovePlugin {
        instance_id: u64,
    },
    OpenPluginUI {
        instance_id: u64,
    },
    ClosePluginUI {
        instance_id: u64,
    },
}

struct AddRequest {
    plugin_uri: String,
    instance_id: u64,
    display_name: String,
    format: String,
    scan_info: Option<crate::plugin::PluginInfo>,
    stable_id: String,
    lv2_state: Vec<StateEntry>,
    plugin_state: Option<Vec<u8>>,
    params: Vec<(usize, f32)>,
    bypassed: bool,
    enabled: bool,
    hold: bool,
    sample_rate: Option<u32>,
}

fn cancel_queued_adds(ops: &mut VecDeque<InternalOp>, instance_id: u64) -> usize {
    let before = ops.len();
    ops.retain(|op| !matches!(op, InternalOp::AddPlugin(req) if req.instance_id == instance_id));
    before - ops.len()
}

#[derive(Default)]
struct RestartLoopGuard {
    last_reload: Option<Instant>,
    rapid: u32,
}

impl RestartLoopGuard {
    fn allow(&mut self, now: Instant) -> bool {
        match self.last_reload {
            Some(t) if now.duration_since(t) < RESTART_LOOP_WINDOW => self.rapid += 1,
            _ => self.rapid = 0,
        }
        if self.rapid > MAX_RAPID_RESTART_RELOADS {
            return false;
        }
        self.last_reload = Some(now);
        true
    }
}

struct Lv2Zombie {
    _instance: Rc<crate::lv2::host::Lv2PluginInstance>,
    pending: crate::lv2::ui::PendingUiClose,
}

#[derive(Clone)]
struct PluginMeta {
    plugin_uri: String,
    display_name: String,
    format: String,
    scan_info: Option<crate::plugin::PluginInfo>,
    stable_id: String,
}

#[derive(Clone)]
struct RelinkEnd {
    instance_id: Option<u64>,
    node_id: ObjectId,
    node_name: String,
    port_name: String,
}

#[derive(Clone)]
struct PendingRelink {
    output: RelinkEnd,
    input: RelinkEnd,
    deadline: Instant,
}

struct RemotePlugin {
    process: Option<PluginProcess>,
    generation: u32,
    req: AddRequest,
    node_id: Option<ObjectId>,
    links: Vec<PendingRelink>,
    deaths: Vec<Instant>,
    lost: Vec<Instant>,
    respawn_at: Option<Instant>,
    up_since: Option<Instant>,
    overrun_logged: Option<Instant>,
}

#[derive(Default)]
struct CrashHistory {
    deaths: Vec<Instant>,
    lost: Vec<Instant>,
}

#[derive(Default)]
struct TornDown {
    plugins: Vec<AddRequest>,
    relinks: Vec<PendingRelink>,
    parked: Vec<(u64, RemotePlugin)>,
    history: HashMap<u64, CrashHistory>,
}

#[derive(Default)]
struct Carryover {
    midi_mappings: crate::midi::MidiMappingTable,
    plugins: Vec<AddRequest>,
    relinks: Vec<PendingRelink>,
    parked: Vec<(u64, RemotePlugin)>,
    history: HashMap<u64, CrashHistory>,
    lv2_zombies: Vec<Lv2Zombie>,
    owned: Vec<(String, OwnedNodeSpec)>,
}

pub fn start(
    graph: Arc<GraphState>,
    tick_interval_ms: u64,
    operation_cooldown_ms: u64,
) -> (Receiver<PwEvent>, Sender<PwCommand>) {
    start_with(graph, tick_interval_ms, operation_cooldown_ms, false)
}

pub fn start_isolated(
    graph: Arc<GraphState>,
    tick_interval_ms: u64,
    operation_cooldown_ms: u64,
) -> (Receiver<PwEvent>, Sender<PwCommand>) {
    start_with(graph, tick_interval_ms, operation_cooldown_ms, true)
}

fn start_with(
    graph: Arc<GraphState>,
    tick_interval_ms: u64,
    operation_cooldown_ms: u64,
    isolated: bool,
) -> (Receiver<PwEvent>, Sender<PwCommand>) {
    let (event_tx, event_rx) = std::sync::mpsc::channel();
    let (cmd_tx, cmd_rx) = std::sync::mpsc::channel::<PwCommand>();

    let router = Arc::new(Mutex::new(Router::default()));

    std::thread::spawn({
        let router = router.clone();
        let event_tx = event_tx.clone();
        move || {
            while let Ok(cmd) = cmd_rx.recv() {
                route(&router, cmd, &event_tx);
            }
        }
    });

    let tick = tick_interval_ms.clamp(1, 20);
    let cooldown = operation_cooldown_ms.max(1);
    let cmd_tx_for_pw = cmd_tx.clone();

    std::thread::spawn(move || {
        connection::reconnect_loop(
            graph,
            event_tx,
            cmd_tx_for_pw,
            router,
            tick,
            cooldown,
            isolated,
        )
    });

    (event_rx, cmd_tx)
}

struct Host {
    graph: Arc<GraphState>,
    context: ContextRc,
    core: CoreRc,
    registry: RegistryRc,
    event_tx: Sender<PwEvent>,
    cmd_tx: Sender<PwCommand>,
    urid_mapper: Arc<crate::lv2::urid::UridMapper>,
    isolated: bool,
    tick_ms: u64,
    cooldown_ms: u64,
    remote: RefCell<HashMap<u64, RemotePlugin>>,
    carried_history: RefCell<HashMap<u64, CrashHistory>>,
    remote_tx: pipewire::channel::Sender<RemoteMsg>,
    next_generation: Cell<u32>,
    states_waiting: RefCell<HashSet<u64>>,
    states_deadline: Cell<Option<Instant>>,
    last_remote_links: Cell<Instant>,
    default_rate: Cell<u32>,
    live_rate: Cell<u32>,
    quantum: Cell<u32>,
    operation_cooldown: Duration,

    lv2_instances: InstanceMap<crate::lv2::host::Lv2PluginInstance>,
    lv2_filters: RefCell<HashMap<u64, crate::plugin::filters::Lv2FilterNode>>,
    clap_instances: InstanceMap<crate::clap::host::ClapPluginInstance>,
    clap_filters: RefCell<HashMap<u64, crate::plugin::filters::ClapFilterNode>>,
    vst3_instances: InstanceMap<crate::vst3::host::Vst3PluginInstance>,
    vst2_instances: InstanceMap<crate::vst2::host::Vst2PluginInstance>,
    vst3_filters: RefCell<HashMap<u64, crate::plugin::filters::Vst3FilterNode>>,
    vst2_filters: RefCell<HashMap<u64, crate::plugin::filters::Vst2FilterNode>>,
    ladspa_instances: InstanceMap<crate::ladspa::host::LadspaPluginInstance>,
    ladspa_filters: RefCell<HashMap<u64, crate::plugin::filters::LadspaFilterNode>>,
    meta: RefCell<HashMap<u64, PluginMeta>>,

    midi_mapping_table: RefCell<crate::midi::MidiMappingTable>,

    pending_ops: RefCell<VecDeque<InternalOp>>,
    requested_links: RefCell<HashMap<(ObjectId, ObjectId), Instant>>,
    relinks: RefCell<Vec<PendingRelink>>,
    last_reload: RefCell<HashMap<u64, Instant>>,
    restart_guards: RefCell<HashMap<u64, RestartLoopGuard>>,
    silenced: RefCell<HashSet<u64>>,
    lv2_zombies: RefCell<Vec<Lv2Zombie>>,
    reported_params: RefCell<HashMap<u64, Vec<(usize, f32)>>>,
    reported_outputs: RefCell<HashMap<u64, Vec<(usize, f32)>>>,
    last_lv2_state: RefCell<HashMap<u64, Vec<crate::lv2::state::StateEntry>>>,
    last_param_report: Cell<Instant>,
    last_latency_report: Cell<Instant>,
    latencies: RefCell<HashMap<u64, u32>>,
    sent_delays: RefCell<HashMap<u64, (ObjectId, super::alignment::PortDelays)>>,
    alignment_basis: RefCell<Option<latency::AlignmentBasis>>,
    last_label_report: Cell<Instant>,
    last_op_time: Cell<Instant>,
    changes_pending: Cell<bool>,
    owned: RefCell<HashMap<String, (OwnedNodeSpec, OwnedNode)>>,
    node_proxies: RefCell<HashMap<ObjectId, (Rc<PwNode>, NodeListener)>>,
    device_proxies: RefCell<HashMap<ObjectId, (Rc<PwDevice>, DeviceListener)>>,
    alsa_hw: RefCell<AlsaHw>,
    hw_controls: RefCell<HashMap<ObjectId, Option<HwControl>>>,
    last_hw_poll: Cell<Instant>,
    clock: Rc<RefCell<ClockSettings>>,
    settings: RefCell<Option<(ObjectId, MetadataListener, PwMetadata)>>,
    quantum_guard: RefCell<Guard>,
    quantum_probes: RefCell<Vec<(NodeListener, PwNode)>>,
    last_quantum_check: Cell<Instant>,
    profiler: RefCell<Option<super::listen::Profiler>>,
    profiler_id: Cell<Option<ObjectId>>,
    profiler_module: Cell<bool>,
    clock_watch: Rc<RefCell<super::clock::ClockWatch>>,
    last_clock_report: Cell<Instant>,
    sent_clock: RefCell<Option<super::clock::ClockStatus>>,
    graph_published: Cell<bool>,
    last_graph_report: Cell<Instant>,
    mix: MixCtx,
}

struct HostInit<'a> {
    graph: &'a Arc<GraphState>,
    context: &'a ContextRc,
    core: &'a CoreRc,
    registry: &'a RegistryRc,
    event_tx: &'a Sender<PwEvent>,
    cmd_tx: &'a Sender<PwCommand>,
    urid_mapper: &'a Arc<crate::lv2::urid::UridMapper>,
    remote_tx: pipewire::channel::Sender<RemoteMsg>,
    isolated: bool,
    tick_interval_ms: u64,
    operation_cooldown_ms: u64,
}

impl Host {
    fn new(init: HostInit<'_>, carry: &mut Carryover) -> Host {
        let HostInit {
            graph,
            context,
            core,
            registry,
            event_tx,
            cmd_tx,
            urid_mapper,
            remote_tx,
            isolated,
            tick_interval_ms,
            operation_cooldown_ms,
        } = init;
        Host {
            graph: graph.clone(),
            context: context.clone(),
            core: core.clone(),
            registry: registry.clone(),
            event_tx: event_tx.clone(),
            cmd_tx: cmd_tx.clone(),
            urid_mapper: urid_mapper.clone(),
            isolated,
            tick_ms: tick_interval_ms,
            cooldown_ms: operation_cooldown_ms,
            remote: RefCell::new(HashMap::new()),
            carried_history: RefCell::new(HashMap::new()),
            remote_tx,
            next_generation: Cell::new(0),
            states_waiting: RefCell::new(HashSet::new()),
            states_deadline: Cell::new(None),
            last_remote_links: Cell::new(Instant::now()),
            default_rate: Cell::new(48000),
            live_rate: Cell::new(0),
            quantum: Cell::new(1024),
            operation_cooldown: Duration::from_millis(operation_cooldown_ms),
            lv2_instances: RefCell::new(HashMap::new()),
            lv2_filters: RefCell::new(HashMap::new()),
            clap_instances: RefCell::new(HashMap::new()),
            clap_filters: RefCell::new(HashMap::new()),
            vst3_instances: RefCell::new(HashMap::new()),
            vst2_instances: RefCell::new(HashMap::new()),
            vst3_filters: RefCell::new(HashMap::new()),
            vst2_filters: RefCell::new(HashMap::new()),
            ladspa_instances: RefCell::new(HashMap::new()),
            ladspa_filters: RefCell::new(HashMap::new()),
            meta: RefCell::new(HashMap::new()),
            midi_mapping_table: RefCell::new(std::mem::take(&mut carry.midi_mappings)),
            pending_ops: RefCell::new(VecDeque::new()),
            requested_links: RefCell::new(HashMap::new()),
            relinks: RefCell::new(Vec::new()),
            last_reload: RefCell::new(HashMap::new()),
            restart_guards: RefCell::new(HashMap::new()),
            silenced: RefCell::new(HashSet::new()),
            lv2_zombies: RefCell::new(std::mem::take(&mut carry.lv2_zombies)),
            reported_params: RefCell::new(HashMap::new()),
            reported_outputs: RefCell::new(HashMap::new()),
            last_lv2_state: RefCell::new(HashMap::new()),
            last_param_report: Cell::new(Instant::now()),
            last_latency_report: Cell::new(Instant::now()),
            latencies: RefCell::new(HashMap::new()),
            sent_delays: RefCell::new(HashMap::new()),
            alignment_basis: RefCell::new(None),
            last_label_report: Cell::new(Instant::now()),
            last_op_time: Cell::new(Instant::now() - Duration::from_secs(1)),
            changes_pending: Cell::new(false),
            owned: RefCell::new(HashMap::new()),
            node_proxies: RefCell::new(HashMap::new()),
            device_proxies: RefCell::new(HashMap::new()),
            alsa_hw: RefCell::new(AlsaHw::default()),
            hw_controls: RefCell::new(HashMap::new()),
            last_hw_poll: Cell::new(Instant::now()),
            clock: Rc::new(RefCell::new(ClockSettings::default())),
            settings: RefCell::new(None),
            quantum_guard: RefCell::new(Guard::default()),
            quantum_probes: RefCell::new(Vec::new()),
            last_quantum_check: Cell::new(Instant::now()),
            profiler: RefCell::new(None),
            profiler_id: Cell::new(None),
            profiler_module: Cell::new(false),
            clock_watch: Rc::new(RefCell::new(super::clock::ClockWatch::default())),
            last_clock_report: Cell::new(Instant::now()),
            sent_clock: RefCell::new(None),
            graph_published: Cell::new(false),
            last_graph_report: Cell::new(Instant::now()),
            mix: MixCtx {
                graph: graph.clone(),
                event_tx: event_tx.clone(),
                mixer: Rc::new(RefCell::new(mixer::Mixer::default())),
                timings: Rc::new(RefCell::new(HashMap::new())),
            },
        }
    }

    fn current_rate(&self) -> u32 {
        match self.live_rate.get() {
            0 => self.default_rate.get(),
            r => r,
        }
    }
}
