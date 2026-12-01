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
use super::state::GraphState;
use super::types::*;

type StateEntry = crate::lv2::state::StateEntry;

#[derive(Clone)]
struct MixCtx {
    graph: Arc<GraphState>,
    event_tx: Sender<PwEvent>,
    mixer: Rc<RefCell<mixer::Mixer>>,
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
}
type InstanceMap<V> = RefCell<HashMap<u64, Rc<RefCell<V>>>>;

const RECONNECT_MIN: Duration = Duration::from_secs(1);
const RECONNECT_MAX: Duration = Duration::from_secs(8);
const RELINK_TIMEOUT_RELOAD: Duration = Duration::from_secs(10);
const RELINK_TIMEOUT_RECONNECT: Duration = Duration::from_secs(30);
const MIN_RELOAD_INTERVAL: Duration = Duration::from_secs(5);
const RESTART_LOOP_WINDOW: Duration = Duration::from_secs(10);
const MAX_RAPID_RESTART_RELOADS: u32 = 2;
const PARAM_REPORT_INTERVAL: Duration = Duration::from_millis(100);
const LINK_REQUEST_GRACE: Duration = Duration::from_secs(1);
const REMOTE_DEATH_WINDOW: Duration = Duration::from_secs(30);
const MAX_REMOTE_DEATHS: usize = 2;
const REMOTE_STATES_TIMEOUT: Duration = Duration::from_secs(2);
const REMOTE_LINK_SNAPSHOT_INTERVAL: Duration = Duration::from_secs(1);
const REMOTE_RECONNECT_DELAY: Duration = Duration::from_secs(2);
const REMOTE_LOST_WINDOW: Duration = Duration::from_secs(60);
const MAX_REMOTE_LOST: usize = 3;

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
    sample_rate: Option<u32>,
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
    _instance: Rc<RefCell<crate::lv2::host::Lv2PluginInstance>>,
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
}

fn copy_request(req: &AddRequest) -> AddRequest {
    AddRequest {
        plugin_uri: req.plugin_uri.clone(),
        instance_id: req.instance_id,
        display_name: req.display_name.clone(),
        format: req.format.clone(),
        scan_info: req.scan_info.clone(),
        stable_id: req.stable_id.clone(),
        lv2_state: req.lv2_state.clone(),
        plugin_state: req.plugin_state.clone(),
        params: req.params.clone(),
        bypassed: req.bypassed,
        enabled: req.enabled,
        sample_rate: None,
    }
}

fn remote_death_allows_restart(deaths: &mut Vec<Instant>, now: Instant) -> bool {
    deaths.retain(|t| now.duration_since(*t) < REMOTE_DEATH_WINDOW);
    deaths.push(now);
    deaths.len() < MAX_REMOTE_DEATHS
}

fn remote_lost_is_transient(lost: &mut Vec<Instant>, now: Instant) -> bool {
    lost.retain(|t| now.duration_since(*t) < REMOTE_LOST_WINDOW);
    lost.push(now);
    lost.len() <= MAX_REMOTE_LOST
}

#[derive(Default)]
struct Carryover {
    midi_mappings: crate::midi::MidiMappingTable,
    plugins: Vec<AddRequest>,
    relinks: Vec<PendingRelink>,
    lv2_zombies: Vec<Lv2Zombie>,
    owned: Vec<(String, OwnedNodeSpec)>,
}

#[derive(Default)]
struct Router {
    tx: Option<pipewire::channel::Sender<PwCommand>>,
    deferred: Vec<PwCommand>,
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
                let mut r = router.lock().unwrap_or_else(|e| e.into_inner());
                let cmd = match r.tx.as_ref() {
                    Some(tx) => match tx.send(cmd) {
                        Ok(()) => continue,
                        Err(cmd) => cmd,
                    },
                    None => cmd,
                };
                match cmd {
                    PwCommand::RequestPluginStates => {
                        let _ = event_tx.send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
                    }
                    PwCommand::Connect { .. }
                    | PwCommand::Disconnect { .. }
                    | PwCommand::OpenPluginUI { .. }
                    | PwCommand::ClosePluginUI { .. }
                    | PwCommand::StartMidiLearn { .. }
                    | PwCommand::CancelMidiLearn
                    | PwCommand::SetMediaNames { .. }
                    | PwCommand::SetNodeVolume { .. }
                    | PwCommand::SetNodeMute { .. }
                    | PwCommand::SetNodeHwVolume { .. }
                    | PwCommand::SetNodeHwMute { .. }
                    | PwCommand::SetDeviceProfile { .. } => {
                        log::debug!("PipeWire disconnected; dropping {:?}", cmd);
                    }
                    other => r.deferred.push(other),
                }
            }
        }
    });

    let tick = tick_interval_ms.clamp(1, 20);
    let cooldown = operation_cooldown_ms.max(1);
    let cmd_tx_for_pw = cmd_tx.clone();

    std::thread::spawn(move || {
        pipewire::init();
        let urid_mapper = Arc::new(crate::lv2::urid::UridMapper::new());
        let mut carry = Carryover::default();
        let mut backoff = RECONNECT_MIN;
        let mut outage_reported = false;

        loop {
            let mut connected = false;
            let result = run_pipewire_thread(
                &graph,
                &event_tx,
                &cmd_tx_for_pw,
                &router,
                &urid_mapper,
                &mut carry,
                tick,
                cooldown,
                isolated,
                &mut connected,
            );
            router.lock().unwrap_or_else(|e| e.into_inner()).tx = None;
            if isolated {
                if let Err(e) = &result {
                    log::error!("Plugin host: {}", e);
                }
                crate::exit_now(crate::plugin::host_process::EXIT_PIPEWIRE_LOST);
            }

            let msg = match result {
                Ok(()) => "PipeWire main loop exited".to_string(),
                Err(e) => e,
            };
            if connected {
                outage_reported = false;
                backoff = RECONNECT_MIN;
                clear_graph(&graph, &event_tx);
            }
            if !outage_reported {
                log::error!("PipeWire: {} — reconnecting", msg);
                let event = PwEvent::Error(format!("{} — reconnecting to PipeWire…", msg));
                if event_tx.send(event).is_err() {
                    break;
                }
                outage_reported = true;
            } else {
                log::debug!("PipeWire reconnect failed: {}", msg);
            }

            std::thread::sleep(backoff);
            backoff = (backoff * 2).min(RECONNECT_MAX);
        }
    });

    (event_rx, cmd_tx)
}

fn clear_graph(graph: &GraphState, event_tx: &Sender<PwEvent>) {
    for link in graph.get_all_links() {
        let _ = event_tx.send(PwEvent::LinkRemoved(link.id));
    }
    for node in graph.get_all_nodes() {
        for port in graph.get_ports_for_node(node.id) {
            let _ = event_tx.send(PwEvent::PortRemoved {
                port_id: port.id,
                node_id: port.node_id,
            });
        }
        let _ = event_tx.send(PwEvent::NodeRemoved(node.id));
    }
    graph.clear();
    let _ = event_tx.send(PwEvent::BatchComplete);
}

#[allow(clippy::too_many_arguments)]
fn run_pipewire_thread(
    graph: &Arc<GraphState>,
    event_tx: &Sender<PwEvent>,
    cmd_tx: &Sender<PwCommand>,
    router: &Arc<Mutex<Router>>,
    urid_mapper: &Arc<crate::lv2::urid::UridMapper>,
    carry: &mut Carryover,
    tick_interval_ms: u64,
    operation_cooldown_ms: u64,
    isolated: bool,
    connected: &mut bool,
) -> Result<(), String> {
    let mainloop = MainLoopRc::new(None).map_err(|e| e.to_string())?;
    let context = ContextRc::new(&mainloop, None).map_err(|e| e.to_string())?;
    let core = context
        .connect_rc(None)
        .map_err(|e| format!("Cannot connect to PipeWire: {}", e))?;
    let registry = core.get_registry_rc().map_err(|e| e.to_string())?;
    *connected = true;

    let (remote_tx, remote_rx) = pipewire::channel::channel::<RemoteMsg>();

    let host = Rc::new(Host {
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
        last_lv2_state: RefCell::new(HashMap::new()),
        last_param_report: Cell::new(Instant::now()),
        last_label_report: Cell::new(Instant::now()),
        last_op_time: Cell::new(Instant::now() - Duration::from_secs(1)),
        changes_pending: Cell::new(false),
        owned: RefCell::new(HashMap::new()),
        node_proxies: RefCell::new(HashMap::new()),
        device_proxies: RefCell::new(HashMap::new()),
        alsa_hw: RefCell::new(AlsaHw::default()),
        hw_controls: RefCell::new(HashMap::new()),
        last_hw_poll: Cell::new(Instant::now()),
        mix: MixCtx {
            graph: graph.clone(),
            event_tx: event_tx.clone(),
            mixer: Rc::new(RefCell::new(mixer::Mixer::default())),
        },
    });

    let lost: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    let _core_listener = {
        let host = host.clone();
        let mainloop = mainloop.clone();
        let lost = lost.clone();
        let router = router.clone();
        core.add_listener_local()
            .info(move |info| {
                if let Some(props) = info.props() {
                    if let Some(rate) = props
                        .get("default.clock.rate")
                        .and_then(|s| s.parse::<u32>().ok())
                        && host.default_rate.replace(rate) != rate
                    {
                        log::info!("PipeWire default sample rate: {} Hz", rate);
                    }
                    if let Some(q) = props
                        .get("default.clock.quantum")
                        .and_then(|s| s.parse::<u32>().ok())
                        && host.quantum.replace(q) != q
                    {
                        log::info!("PipeWire default quantum: {} frames", q);
                    }
                }
            })
            .error(move |id, seq, res, message| {
                if id == pipewire::core::PW_ID_CORE && res == -libc::EPIPE {
                    log::error!("PipeWire connection lost: {}", message);
                    router.lock().unwrap_or_else(|e| e.into_inner()).tx = None;
                    *lost.borrow_mut() = Some(format!("PipeWire connection lost ({})", message));
                    mainloop.quit();
                } else {
                    log::warn!(
                        "PipeWire error: id={} seq={} res={} {}",
                        id,
                        seq,
                        res,
                        message
                    );
                }
            })
            .register()
    };

    let _registry_listener = {
        let host_g = host.clone();
        let host_r = host.clone();
        registry
            .add_listener_local()
            .global(move |global| host_g.on_global(global))
            .global_remove(move |id| host_r.on_global_remove(id))
            .register()
    };

    let _remote_receiver = remote_rx.attach(mainloop.loop_(), {
        let host = host.clone();
        move |msg| host.on_remote_msg(msg)
    });

    let (pw_cmd_tx, pw_cmd_rx) = pipewire::channel::channel::<PwCommand>();
    let _cmd_receiver = pw_cmd_rx.attach(mainloop.loop_(), {
        let host = host.clone();
        move |cmd| host.handle_command(cmd)
    });

    {
        let mut ops = host.pending_ops.borrow_mut();
        for req in carry.plugins.drain(..) {
            ops.push_back(InternalOp::AddPlugin(Box::new(req)));
        }
    }
    for (key, spec) in carry.owned.drain(..) {
        host.set_owned_node(key, Some(spec));
    }
    {
        let deadline = Instant::now() + RELINK_TIMEOUT_RECONNECT;
        let mut relinks = host.relinks.borrow_mut();
        for mut r in carry.relinks.drain(..) {
            r.deadline = deadline;
            relinks.push(r);
        }
    }
    {
        let mut r = router.lock().unwrap_or_else(|e| e.into_inner());
        for cmd in std::mem::take(&mut r.deferred) {
            let _ = pw_cmd_tx.send(cmd);
        }
        r.tx = Some(pw_cmd_tx);
    }

    let timer = mainloop.loop_().add_timer({
        let host = host.clone();
        move |_| host.tick()
    });
    let _ = timer.update_timer(
        Some(Duration::from_millis(tick_interval_ms)),
        Some(Duration::from_millis(tick_interval_ms)),
    );

    log::info!("PipeWire thread connected");
    mainloop.run();

    let _ = timer.update_timer(None, None);
    let (plugins, relinks) = host.teardown_all();
    carry.plugins = plugins;
    carry.relinks = relinks;
    carry.midi_mappings = host.midi_mapping_table.take();
    carry.lv2_zombies = host.lv2_zombies.take();
    carry.owned = host
        .owned
        .take()
        .into_iter()
        .map(|(key, (spec, _node))| (key, spec))
        .collect();

    Err(lost
        .borrow_mut()
        .take()
        .unwrap_or_else(|| "PipeWire main loop stopped".to_string()))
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
    lv2_filters: RefCell<HashMap<u64, crate::lv2::filter::Lv2FilterNode>>,
    clap_instances: InstanceMap<crate::clap::host::ClapPluginInstance>,
    clap_filters: RefCell<HashMap<u64, crate::clap::filter::ClapFilterNode>>,
    vst3_instances: InstanceMap<crate::vst3::host::Vst3PluginInstance>,
    vst2_instances: InstanceMap<crate::vst2::host::Vst2PluginInstance>,
    vst3_filters: RefCell<HashMap<u64, crate::vst3::filter::Vst3FilterNode>>,
    vst2_filters: RefCell<HashMap<u64, crate::vst2::filter::Vst2FilterNode>>,
    ladspa_instances: InstanceMap<crate::ladspa::host::LadspaPluginInstance>,
    ladspa_filters: RefCell<HashMap<u64, crate::ladspa::filter::LadspaFilterNode>>,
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
    last_lv2_state: RefCell<HashMap<u64, Vec<crate::lv2::state::StateEntry>>>,
    last_param_report: Cell<Instant>,
    last_label_report: Cell<Instant>,
    last_op_time: Cell<Instant>,
    changes_pending: Cell<bool>,
    owned: RefCell<HashMap<String, (OwnedNodeSpec, OwnedNode)>>,
    node_proxies: RefCell<HashMap<ObjectId, (Rc<PwNode>, NodeListener)>>,
    device_proxies: RefCell<HashMap<ObjectId, (Rc<PwDevice>, DeviceListener)>>,
    alsa_hw: RefCell<AlsaHw>,
    hw_controls: RefCell<HashMap<ObjectId, Option<HwControl>>>,
    last_hw_poll: Cell<Instant>,
    mix: MixCtx,
}

impl Host {
    fn current_rate(&self) -> u32 {
        match self.live_rate.get() {
            0 => self.default_rate.get(),
            r => r,
        }
    }

    fn on_global(&self, global: &GlobalObject<&DictRef>) {
        match global.type_ {
            ObjectType::Node => {
                if let Some(node) = parse_node(global) {
                    let hide = crate::pipewire::HIDE_UNNAMED_NODES
                        .load(std::sync::atomic::Ordering::Relaxed);
                    if hide && node.name.is_empty() {
                        return;
                    }

                    if node.name == "PulseAudio Volume Control" {
                        return;
                    }

                    let id = node.id;
                    self.graph.insert_node(node.clone());
                    let _ = self.event_tx.send(PwEvent::NodeChanged(node));
                    self.changes_pending.set(true);
                    if !self.isolated {
                        self.watch_node(id);
                    }
                }
            }
            ObjectType::Device => {
                let audio = global
                    .props
                    .as_ref()
                    .and_then(|p| p.get("media.class"))
                    .is_some_and(|c| c == "Audio/Device");
                if audio && !self.isolated {
                    self.watch_device(global);
                }
            }
            ObjectType::Port => {
                if let Some(port) = parse_port(global, &self.graph) {
                    log::debug!(
                        "Port registered: id={} node={} name={:?} dir={:?}",
                        port.id,
                        port.node_id,
                        port.name,
                        port.direction
                    );
                    self.graph.insert_port(port.clone());
                    let _ = self.event_tx.send(PwEvent::PortChanged(port));
                    self.changes_pending.set(true);
                } else {
                    log::debug!(
                        "Port global {} could not be parsed (props: {:?})",
                        global.id,
                        global.props.as_ref().map(|p| props_to_debug(p))
                    );
                }
            }
            ObjectType::Link => {
                if let Some(link) = parse_link_from_props(global) {
                    self.graph.insert_link(link.clone());
                    let _ = self.event_tx.send(PwEvent::LinkChanged(link));
                    self.changes_pending.set(true);
                }
            }
            _ => {}
        }
    }

    fn watch_node(&self, id: ObjectId) {
        if self.node_proxies.borrow().contains_key(&id) {
            return;
        }
        let global = GlobalObject::<&DictRef> {
            id,
            permissions: PermissionFlags::empty(),
            type_: ObjectType::Node,
            version: 0,
            props: None,
        };
        let proxy = match self.registry.bind::<PwNode, _>(&global) {
            Ok(proxy) => proxy,
            Err(e) => {
                log::debug!("Could not bind node {}: {}", id, e);
                return;
            }
        };
        let proxy = Rc::new(proxy);
        let weak = Rc::downgrade(&proxy);
        let on_info = self.mix.clone();
        let on_param = self.mix.clone();
        let listener = proxy
            .add_listener_local()
            .info(move |info| {
                if info.change_mask().contains(NodeChangeMask::PARAMS)
                    && let Some(node) = weak.upgrade()
                    && info.params().iter().any(|p| {
                        p.id() == ParamType::Props
                            && p.flags().contains(libspa::param::ParamInfoFlags::READ)
                    })
                {
                    node.enum_params(0, Some(ParamType::Props), 0, u32::MAX);
                }
                if !info.change_mask().contains(NodeChangeMask::PROPS) {
                    return;
                }
                let Some(props) = info.props() else { return };
                let device = props
                    .get("device.id")
                    .and_then(|d| d.parse::<ObjectId>().ok())
                    .zip(
                        props
                            .get("card.profile.device")
                            .and_then(|d| d.parse::<i32>().ok()),
                    );
                let title = props.get("media.name").unwrap_or_default().to_string();
                let has_app = props.get("application.name").is_some_and(|a| !a.is_empty());
                let link_group = props
                    .get("node.link-group")
                    .filter(|g| !g.is_empty())
                    .map(str::to_string);
                let class = props.get("media.class").unwrap_or_default();
                let alsa = props
                    .get("alsa.card")
                    .and_then(|c| c.parse::<u32>().ok())
                    .zip(props.get("alsa.device").and_then(|d| d.parse::<u32>().ok()))
                    .filter(|_| class == "Audio/Sink")
                    .map(|(card, dev)| (card, dev, false));
                {
                    let mut m = on_info.mixer.borrow_mut();
                    let n = m.nodes.entry(id).or_default();
                    n.device = device;
                    n.alsa = alsa;
                    n.title = title;
                    n.has_app = has_app;
                    n.link_group = link_group;
                }
                on_info.refresh(id);
            })
            .param(move |_seq, kind, _index, _next, pod| {
                if kind != ParamType::Props {
                    return;
                }
                let Some(volume) = pod.and_then(|p| mixer::parse_props(p.as_bytes())) else {
                    return;
                };
                on_param.mixer.borrow_mut().nodes.entry(id).or_default().props = Some(volume);
                on_param.refresh(id);
            })
            .register();
        proxy.subscribe_params(&[ParamType::Props]);
        self.node_proxies.borrow_mut().insert(id, (proxy, listener));
    }

    fn watch_device(&self, global: &GlobalObject<&DictRef>) {
        let id = global.id;
        if self.device_proxies.borrow().contains_key(&id) {
            return;
        }
        let proxy = match self.registry.bind::<PwDevice, _>(global) {
            Ok(proxy) => proxy,
            Err(e) => {
                log::debug!("Could not bind device {}: {}", id, e);
                return;
            }
        };
        let name = global
            .props
            .as_ref()
            .and_then(|p| {
                p.get("device.description")
                    .or_else(|| p.get("device.nick"))
                    .or_else(|| p.get("device.name"))
            })
            .unwrap_or("Audio device")
            .to_string();
        self.graph.insert_device(id, name);
        let proxy = Rc::new(proxy);
        let weak = Rc::downgrade(&proxy);
        let ctx = self.mix.clone();
        let listener = proxy
            .add_listener_local()
            .info(move |info| {
                if !info.change_mask().contains(DeviceChangeMask::PARAMS) {
                    return;
                }
                let Some(device) = weak.upgrade() else { return };
                for kind in [ParamType::Profile, ParamType::EnumProfile, ParamType::Route] {
                    let readable = info.params().iter().any(|p| {
                        p.id() == kind && p.flags().contains(libspa::param::ParamInfoFlags::READ)
                    });
                    if readable {
                        device.enum_params(0, Some(kind), 0, u32::MAX);
                    }
                }
            })
            .param(move |_seq, kind, index, _next, pod| {
                let bytes = pod.map(|p| p.as_bytes());
                match kind {
                    ParamType::EnumProfile => {
                        if let Some(profile) = bytes.and_then(mixer::parse_profile)
                            && ctx.graph.set_device_profile(id, index, profile)
                        {
                            let _ = ctx.event_tx.send(PwEvent::DevicesChanged);
                        }
                        return;
                    }
                    ParamType::Profile => {
                        let current = bytes.and_then(mixer::parse_profile).map(|p| p.index);
                        if ctx.graph.set_device_current(id, current) {
                            let nodes = {
                                let mut m = ctx.mixer.borrow_mut();
                                m.routes.remove(&id);
                                m.nodes_on_device(id)
                            };
                            for node in nodes {
                                ctx.refresh(node);
                            }
                            let _ = ctx.event_tx.send(PwEvent::DevicesChanged);
                        }
                        return;
                    }
                    ParamType::Route => {}
                    _ => return,
                }
                let Some(route) = bytes.and_then(mixer::parse_route) else {
                    return;
                };
                let nodes = {
                    let mut m = ctx.mixer.borrow_mut();
                    m.set_route(id, index, route);
                    m.nodes_on_device(id)
                };
                for node in nodes {
                    ctx.refresh(node);
                }
            })
            .register();
        proxy.subscribe_params(&[ParamType::Profile, ParamType::EnumProfile, ParamType::Route]);
        self.device_proxies.borrow_mut().insert(id, (proxy, listener));
    }

    fn set_node_level(&self, id: ObjectId, volume: Option<f32>, mute: Option<bool>) {
        let Some((target, mut level)) = self.mix.mixer.borrow().effective(id) else {
            return;
        };
        if let Some(v) = volume {
            level.channels = mixer::scaled(&level, v);
        }
        if let Some(m) = mute {
            level.mute = m;
        }
        match target {
            mixer::VolumeTarget::Node(node_id) => {
                let Some(bytes) = mixer::props_pod(&level) else { return };
                let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else { return };
                if let Some((proxy, _)) = self.node_proxies.borrow().get(&node_id) {
                    proxy.set_param(ParamType::Props, 0, pod);
                }
            }
            mixer::VolumeTarget::Route {
                device_id,
                index,
                device,
            } => {
                let Some(bytes) = mixer::route_pod(index, device, &level) else { return };
                let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else { return };
                if let Some((proxy, _)) = self.device_proxies.borrow().get(&device_id) {
                    proxy.set_param(ParamType::Route, 0, pod);
                }
            }
        }
    }

    fn hw_control(&self, id: ObjectId) -> Option<HwControl> {
        if let Some(c) = self.hw_controls.borrow().get(&id) {
            return c.clone();
        }
        let (card, device, capture) = self.mix.mixer.borrow().nodes.get(&id)?.alsa?;
        let found = self.alsa_hw.borrow_mut().find(card, device, capture);
        self.hw_controls.borrow_mut().insert(id, found.clone());
        found
    }

    fn refresh_hw(&self, id: ObjectId) {
        let hw = if self.mix.mixer.borrow().controls_hardware(id) {
            self.hw_control(id)
                .and_then(|c| self.alsa_hw.borrow_mut().read(&c))
        } else {
            None
        };
        if self.graph.set_node_hw_volume(id, hw)
            && let Some(node) = self.graph.get_node(id)
        {
            let _ = self.event_tx.send(PwEvent::NodeChanged(node));
        }
    }

    fn poll_hw(&self, now: Instant) {
        let hw_nodes: Vec<(ObjectId, u32)> = {
            let m = self.mix.mixer.borrow();
            m.nodes
                .iter()
                .filter_map(|(id, n)| n.alsa.map(|(card, _, _)| (*id, card)))
                .collect()
        };
        let full = now.duration_since(self.last_hw_poll.get()) >= Duration::from_secs(1);
        if full {
            self.last_hw_poll.set(now);
            let cards: Vec<u32> = hw_nodes.iter().map(|(_, c)| *c).collect();
            self.alsa_hw.borrow_mut().retain_cards(&cards);
            for (id, _) in &hw_nodes {
                self.refresh_hw(*id);
            }
            return;
        }
        let changed = self.alsa_hw.borrow_mut().changed_cards();
        if changed.is_empty() {
            return;
        }
        for (id, card) in &hw_nodes {
            if changed.contains(card) {
                self.refresh_hw(*id);
            }
        }
    }

    fn set_hw_level(&self, id: ObjectId, volume: Option<f32>, mute: Option<bool>) {
        if !self.mix.mixer.borrow().controls_hardware(id) {
            return;
        }
        let Some(control) = self.hw_control(id) else { return };
        {
            let mut hw = self.alsa_hw.borrow_mut();
            if let Some(v) = volume {
                hw.set_level(&control, v);
            }
            if let Some(m) = mute {
                hw.set_mute(&control, m);
            }
        }
        self.refresh_hw(id);
    }

    fn set_device_profile(&self, device_id: ObjectId, index: i32) {
        let Some(bytes) = mixer::profile_pod(index) else { return };
        let Some(pod) = libspa::pod::Pod::from_bytes(&bytes) else { return };
        if let Some((proxy, _)) = self.device_proxies.borrow().get(&device_id) {
            log::info!("Switching device {} to profile {}", device_id, index);
            proxy.set_param(ParamType::Profile, 0, pod);
        }
    }

    fn set_media_names(&self, _enabled: bool) {
        let ids: Vec<ObjectId> = self.mix.mixer.borrow().nodes.keys().copied().collect();
        for id in ids {
            self.mix.refresh(id);
        }
        self.changes_pending.set(true);
    }

    fn on_global_remove(&self, id: ObjectId) {
        self.node_proxies.borrow_mut().remove(&id);
        self.device_proxies.borrow_mut().remove(&id);
        self.hw_controls.borrow_mut().remove(&id);
        if self.graph.remove_device(id) {
            let _ = self.event_tx.send(PwEvent::DevicesChanged);
        }
        {
            let mut m = self.mix.mixer.borrow_mut();
            m.nodes.remove(&id);
            m.routes.remove(&id);
        }
        if self.graph.remove_node(id).is_some() {
            for link_id in self.graph.cleanup_node(id) {
                let _ = self.event_tx.send(PwEvent::LinkRemoved(link_id));
            }
            let _ = self.event_tx.send(PwEvent::NodeRemoved(id));
            self.changes_pending.set(true);
        } else if let Some(port) = self.graph.remove_port(id) {
            for link_id in self.graph.cleanup_port(id) {
                let _ = self.event_tx.send(PwEvent::LinkRemoved(link_id));
            }
            let _ = self.event_tx.send(PwEvent::PortRemoved {
                port_id: id,
                node_id: port.node_id,
            });
            self.changes_pending.set(true);
        } else if self.graph.remove_link(id).is_some() {
            let _ = self.event_tx.send(PwEvent::LinkRemoved(id));
            self.changes_pending.set(true);
        }
    }

    fn handle_command(&self, cmd: PwCommand) {
        let Some(cmd) = self.route_remote(cmd) else {
            return;
        };
        match cmd {
            PwCommand::SetPluginParameter {
                instance_id,
                port_index,
                value,
            } => {
                let applied: Option<Option<f32>> =
                    if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
                        let inst = inst.borrow_mut();
                        inst.set_parameter(port_index, value);
                        Some(slot_value(&inst.port_updates, port_index))
                    } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
                        let inst = inst.borrow_mut();
                        inst.set_parameter(port_index, value);
                        Some(slot_value(&inst.port_updates, port_index))
                    } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
                        let inst = inst.borrow_mut();
                        inst.set_parameter(port_index, value);
                        Some(slot_value(&inst.port_updates, port_index))
                    } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
                        let inst = inst.borrow();
                        inst.set_parameter(port_index, value);
                        Some(slot_value(&inst.port_updates, port_index))
                    } else if let Some(inst) = self.ladspa_instances.borrow().get(&instance_id) {
                        let inst = inst.borrow();
                        inst.set_parameter(port_index, value);
                        Some(slot_value(&inst.port_updates, port_index))
                    } else {
                        None
                    };
                match applied {
                    Some(Some(value)) => {
                        if let Some(prev) = self.reported_params.borrow_mut().get_mut(&instance_id)
                        {
                            upsert_param(prev, port_index, value);
                        }
                        let _ =
                            self.event_tx
                                .send(PwEvent::Plugin(PluginEvent::ParameterChanged {
                                    instance_id,
                                    port_index,
                                    value,
                                }));
                    }
                    Some(None) => {}
                    None => {
                        self.patch_queued_add(instance_id, |req| {
                            upsert_param(&mut req.params, port_index, value)
                        });
                    }
                }
            }
            PwCommand::ReloadPluginWithState {
                instance_id,
                lv2_state,
                params,
            } => self.reload_plugin_with_state(instance_id, lv2_state, params),
            PwCommand::SetPluginBypass {
                instance_id,
                bypassed,
            } => {
                if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
                    inst.borrow_mut().set_bypassed(bypassed);
                } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
                    inst.borrow_mut().set_bypassed(bypassed);
                } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
                    inst.borrow_mut().set_bypassed(bypassed);
                } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
                    inst.borrow().set_bypassed(bypassed);
                } else if let Some(inst) = self.ladspa_instances.borrow().get(&instance_id) {
                    inst.borrow().set_bypassed(bypassed);
                } else {
                    self.patch_queued_add(instance_id, |req| req.bypassed = bypassed);
                }
            }
            PwCommand::SetPluginEnabled {
                instance_id,
                enabled,
            } => {
                if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
                    f.set_enabled(enabled);
                } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
                    f.set_enabled(enabled);
                } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
                    f.set_enabled(enabled);
                } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
                    f.set_enabled(enabled);
                } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
                    f.set_enabled(enabled);
                } else {
                    self.patch_queued_add(instance_id, |req| req.enabled = enabled);
                }
            }
            PwCommand::RenamePlugin {
                instance_id,
                display_name,
            } => {
                let live = match self.meta.borrow_mut().get_mut(&instance_id) {
                    Some(meta) => {
                        meta.display_name = display_name.clone();
                        true
                    }
                    None => false,
                };
                if !live {
                    self.patch_queued_add(instance_id, |req| req.display_name = display_name);
                }
            }
            PwCommand::StartMidiLearn {
                instance_id,
                port_index,
                ..
            } => {
                self.set_learn_mode_all(false);
                if let Some(filter) = self.lv2_filters.borrow().get(&instance_id) {
                    filter.set_learn_mode(true);
                } else if let Some(filter) = self.clap_filters.borrow().get(&instance_id) {
                    filter.set_learn_mode(true);
                } else if let Some(filter) = self.vst3_filters.borrow().get(&instance_id) {
                    filter.set_learn_mode(true);
                } else if let Some(filter) = self.vst2_filters.borrow().get(&instance_id) {
                    filter.set_learn_mode(true);
                } else if let Some(filter) = self.ladspa_filters.borrow().get(&instance_id) {
                    filter.set_learn_mode(true);
                }
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::MidiLearnStarted {
                        instance_id,
                        port_index,
                    }));
            }
            PwCommand::CancelMidiLearn => {
                self.set_learn_mode_all(false);
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::MidiLearnCancelled));
            }
            PwCommand::AddMidiMapping(mapping) => self.add_midi_mapping(mapping),
            PwCommand::RemoveMidiMapping(source) => {
                let removed = self.midi_mapping_table.borrow_mut().remove(&source);
                if removed.is_some() {
                    self.rebuild_resolved_mappings();
                    let _ = self
                        .event_tx
                        .send(PwEvent::Plugin(PluginEvent::MidiMappingRemoved(source)));
                }
            }
            PwCommand::RemoveMidiMappingsForPlugin { instance_id } => {
                self.remove_midi_mappings_where(|m| m.target.instance_id == instance_id);
            }
            PwCommand::RemoveMidiMappingsForDevice { device_name } => {
                let n = self.remove_midi_mappings_where(|m| m.source.device_name == device_name);
                log::info!("Removed {} MIDI mapping(s) for device '{}'", n, device_name);
            }
            PwCommand::ReplaceMidiMappings(mappings) => {
                let mut table = crate::midi::MidiMappingTable::default();
                for mapping in mappings {
                    table.insert(mapping);
                }
                *self.midi_mapping_table.borrow_mut() = table;
                self.rebuild_resolved_mappings();
            }
            PwCommand::UseLv2Bundle { bundle_uri } => {
                if self.isolated {
                    crate::lv2::use_bundle_world(&bundle_uri);
                }
            }
            PwCommand::RequestPluginStates => self.send_plugin_states(),
            PwCommand::SetOwnedNode { key, spec } => self.set_owned_node(key, spec),
            PwCommand::SetMediaNames { enabled } => self.set_media_names(enabled),
            PwCommand::SetNodeVolume { node_id, volume } => {
                self.set_node_level(node_id, Some(volume), None)
            }
            PwCommand::SetNodeMute { node_id, mute } => self.set_node_level(node_id, None, Some(mute)),
            PwCommand::SetNodeHwVolume { node_id, volume } => {
                self.set_hw_level(node_id, Some(volume), None)
            }
            PwCommand::SetNodeHwMute { node_id, mute } => self.set_hw_level(node_id, None, Some(mute)),
            PwCommand::SetDeviceProfile { device_id, index } => {
                self.set_device_profile(device_id, index)
            }
            PwCommand::Connect {
                output_port_id,
                input_port_id,
            } => self.queue_op(InternalOp::Connect {
                output_port_id,
                input_port_id,
            }),
            PwCommand::Disconnect { link_id } => match self.graph.get_link(link_id) {
                Some(link) => self.queue_op(InternalOp::Disconnect {
                    link_id,
                    output_port_id: link.output_port_id,
                    input_port_id: link.input_port_id,
                }),
                None => log::debug!("Disconnect: link {} is not in the graph, ignoring", link_id),
            },
            PwCommand::AddPlugin {
                plugin_uri,
                instance_id,
                display_name,
                format,
                scan_info,
                lv2_state,
                plugin_state,
                stable_id,
                enabled,
            } => {
                self.queue_op(InternalOp::AddPlugin(Box::new(AddRequest {
                    plugin_uri,
                    instance_id,
                    display_name,
                    format,
                    scan_info,
                    stable_id,
                    lv2_state,
                    plugin_state,
                    params: Vec::new(),
                    bypassed: false,
                    enabled,
                    sample_rate: None,
                })))
            }
            PwCommand::RemovePlugin { instance_id } => {
                self.queue_op(InternalOp::RemovePlugin { instance_id })
            }
            PwCommand::OpenPluginUI { instance_id } => {
                self.queue_op(InternalOp::OpenPluginUI { instance_id })
            }
            PwCommand::ClosePluginUI { instance_id } => {
                self.queue_op(InternalOp::ClosePluginUI { instance_id })
            }
        }
    }

    fn runs_remotely(&self, plugin_uri: &str) -> bool {
        !self.isolated && !crate::ladspa::builtin::is_builtin_uri(plugin_uri)
    }

    fn send_remote(&self, instance_id: u64, cmd: &PwCommand) {
        if let Some(process) = self
            .remote
            .borrow()
            .get(&instance_id)
            .and_then(|r| r.process.as_ref())
        {
            process.send(cmd);
        }
    }

    fn broadcast_remote(&self, cmd: &PwCommand) {
        for r in self.remote.borrow().values() {
            if let Some(process) = &r.process {
                process.send(cmd);
            }
        }
    }

    fn route_remote(&self, cmd: PwCommand) -> Option<PwCommand> {
        let target = match &cmd {
            PwCommand::SetPluginParameter { instance_id, .. }
            | PwCommand::SetPluginBypass { instance_id, .. }
            | PwCommand::SetPluginEnabled { instance_id, .. }
            | PwCommand::RenamePlugin { instance_id, .. }
            | PwCommand::ReloadPluginWithState { instance_id, .. }
            | PwCommand::OpenPluginUI { instance_id }
            | PwCommand::ClosePluginUI { instance_id } => Some(*instance_id),
            PwCommand::StartMidiLearn { instance_id, .. } => {
                self.broadcast_remote(&PwCommand::CancelMidiLearn);
                self.send_remote(*instance_id, &cmd);
                return Some(cmd);
            }
            PwCommand::CancelMidiLearn => {
                self.broadcast_remote(&PwCommand::CancelMidiLearn);
                return Some(cmd);
            }
            _ => None,
        };
        let Some(instance_id) = target else {
            return Some(cmd);
        };
        {
            let mut remote = self.remote.borrow_mut();
            let Some(r) = remote.get_mut(&instance_id) else {
                return Some(cmd);
            };
            match &cmd {
                PwCommand::SetPluginParameter {
                    port_index, value, ..
                } => upsert_param(&mut r.req.params, *port_index, *value),
                PwCommand::SetPluginBypass { bypassed, .. } => r.req.bypassed = *bypassed,
                PwCommand::SetPluginEnabled { enabled, .. } => r.req.enabled = *enabled,
                PwCommand::RenamePlugin { display_name, .. } => {
                    r.req.display_name = display_name.clone()
                }
                PwCommand::ReloadPluginWithState {
                    lv2_state, params, ..
                } => {
                    r.req.lv2_state = lv2_state.clone();
                    for (port_index, value) in params {
                        upsert_param(&mut r.req.params, *port_index, *value);
                    }
                }
                _ => {}
            }
        }
        self.send_remote(instance_id, &cmd);
        None
    }

    fn remote_mappings(&self, instance_id: u64) -> Vec<crate::midi::MidiCcMapping> {
        self.midi_mapping_table
            .borrow()
            .all_mappings()
            .into_iter()
            .filter(|m| m.target.instance_id == instance_id)
            .cloned()
            .collect()
    }

    fn spawn_remote(
        &self,
        mut req: AddRequest,
        relinks: Vec<PendingRelink>,
        deaths: Vec<Instant>,
        lost: Vec<Instant>,
    ) {
        let instance_id = req.instance_id;
        if req.scan_info.is_none() {
            req.scan_info = match req.format.as_str() {
                "CLAP" => crate::clap::scanner::cached_plugin(&req.plugin_uri),
                "VST3" => crate::vst3::scanner::cached_plugin(&req.plugin_uri),
                "VST2" => crate::vst2::scanner::cached_plugin(&req.plugin_uri),
                "LADSPA" => crate::ladspa::scanner::cached_plugin(&req.plugin_uri),
                _ => None,
            };
        }
        if let Some(old) = self.remote.borrow_mut().remove(&instance_id)
            && let Some(process) = old.process
        {
            process.quit();
        }
        let generation = self.next_generation.get().wrapping_add(1);
        self.next_generation.set(generation);
        let process = match PluginProcess::spawn(
            instance_id,
            generation,
            self.tick_ms,
            self.cooldown_ms,
            self.remote_tx.clone(),
        ) {
            Ok(process) => Some(process),
            Err(e) => {
                log::error!(
                    "Could not start a host process for '{}': {}",
                    req.display_name,
                    e
                );
                self.skip_plugin(
                    instance_id,
                    &format!("Its host process could not be started ({e})"),
                );
                None
            }
        };
        if let Some(process) = &process {
            log::info!(
                "{} plugin '{}' (instance {}) runs in its own process",
                req.format,
                req.display_name,
                instance_id
            );
            if req.format == "LV2"
                && let Some(bundle_uri) = crate::lv2::plugin_bundle_uri(&req.plugin_uri)
            {
                process.send(&PwCommand::UseLv2Bundle { bundle_uri });
            }
            process.send(&PwCommand::AddPlugin {
                plugin_uri: req.plugin_uri.clone(),
                instance_id,
                display_name: req.display_name.clone(),
                format: req.format.clone(),
                scan_info: req.scan_info.clone(),
                lv2_state: req.lv2_state.clone(),
                plugin_state: req.plugin_state.clone(),
                stable_id: req.stable_id.clone(),
                enabled: req.enabled,
            });
            for &(port_index, value) in &req.params {
                process.send(&PwCommand::SetPluginParameter {
                    instance_id,
                    port_index,
                    value,
                });
            }
            if req.bypassed {
                process.send(&PwCommand::SetPluginBypass {
                    instance_id,
                    bypassed: true,
                });
            }
            process.send(&PwCommand::ReplaceMidiMappings(
                self.remote_mappings(instance_id),
            ));
        }
        self.relinks.borrow_mut().extend(relinks);
        self.remote.borrow_mut().insert(
            instance_id,
            RemotePlugin {
                process,
                generation,
                req,
                node_id: None,
                links: Vec::new(),
                deaths,
                lost,
                respawn_at: None,
            },
        );
    }

    fn on_remote_msg(&self, msg: RemoteMsg) {
        match msg {
            RemoteMsg::Event {
                instance_id,
                generation,
                event,
            } => self.on_remote_event(instance_id, generation, event),
            RemoteMsg::Exited {
                instance_id,
                generation,
                exit,
            } => self.on_remote_exit(instance_id, generation, exit),
        }
    }

    fn on_remote_event(&self, instance_id: u64, generation: u32, event: PluginEvent) {
        let forward = {
            let mut remote = self.remote.borrow_mut();
            let Some(r) = remote.get_mut(&instance_id) else {
                return;
            };
            if r.generation != generation {
                return;
            }
            match event {
                PluginEvent::PluginAdded { pw_node_id, .. } => {
                    r.node_id = Some(pw_node_id);
                    Some(event)
                }
                PluginEvent::ParameterChanged {
                    port_index, value, ..
                } => {
                    upsert_param(&mut r.req.params, port_index, value);
                    Some(event)
                }
                PluginEvent::PluginStateSaved {
                    ref lv2_state,
                    ref blob,
                    ..
                } => {
                    if !lv2_state.is_empty() {
                        r.req.lv2_state = lv2_state.clone();
                    }
                    if blob.is_some() {
                        r.req.plugin_state = blob.clone();
                    }
                    Some(event)
                }
                PluginEvent::CpuSnapshot { snapshot, .. } => {
                    crate::plugin::cpu_stats::global_cpu_tracker().set_remote(
                        instance_id,
                        r.req.display_name.clone(),
                        snapshot,
                    );
                    None
                }
                PluginEvent::PluginSkipped { .. } => {
                    if let Some(process) = r.process.take() {
                        process.quit();
                    }
                    Some(event)
                }
                PluginEvent::PluginStatesDone
                | PluginEvent::PluginRemoved { .. }
                | PluginEvent::MidiLearnStarted { .. }
                | PluginEvent::MidiLearnCancelled
                | PluginEvent::MidiMappingAdded(_)
                | PluginEvent::MidiMappingRemoved(_)
                | PluginEvent::MidiMappingConflict { .. }
                | PluginEvent::PluginDied { .. } => {
                    if matches!(event, PluginEvent::PluginStatesDone) {
                        drop(remote);
                        self.remote_states_done(instance_id);
                    }
                    None
                }
                other => Some(other),
            }
        };
        if let Some(event) = forward {
            let _ = self.event_tx.send(PwEvent::Plugin(event));
        }
    }

    fn on_remote_exit(&self, instance_id: u64, generation: u32, exit: ChildExit) {
        let now = Instant::now();
        let (name, restart, req, links, deaths, lost) = {
            let mut remote = self.remote.borrow_mut();
            let Some(r) = remote.get_mut(&instance_id) else {
                return;
            };
            if r.generation != generation || r.process.is_none() {
                return;
            }
            r.process = None;
            r.node_id = None;
            if exit == ChildExit::PipeWireLost && remote_lost_is_transient(&mut r.lost, now) {
                log::warn!(
                    "Plugin '{}' lost its PipeWire connection; starting it again shortly",
                    r.req.display_name
                );
                r.respawn_at = Some(now + REMOTE_RECONNECT_DELAY);
                drop(remote);
                crate::plugin::cpu_stats::global_cpu_tracker().unregister(instance_id);
                self.remote_states_done(instance_id);
                return;
            }
            let restart = remote_death_allows_restart(&mut r.deaths, now);
            let deadline = now + RELINK_TIMEOUT_RECONNECT;
            let links: Vec<PendingRelink> = r
                .links
                .iter()
                .cloned()
                .map(|mut l| {
                    l.deadline = deadline;
                    l
                })
                .collect();
            (
                r.req.display_name.clone(),
                restart,
                copy_request(&r.req),
                links,
                r.deaths.clone(),
                r.lost.clone(),
            )
        };
        crate::plugin::cpu_stats::global_cpu_tracker().unregister(instance_id);
        self.remote_states_done(instance_id);
        let reason = exit.describe();
        if restart {
            log::warn!("Plugin '{}' {}; restarting it", name, reason);
        } else {
            log::error!(
                "Plugin '{}' {} again within {}s; leaving it stopped",
                name,
                reason,
                REMOTE_DEATH_WINDOW.as_secs()
            );
        }
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginDied {
                instance_id,
                reason,
                will_restart: restart,
            }));
        if restart {
            self.spawn_remote(req, links, deaths, lost);
        }
    }

    fn remote_states_done(&self, instance_id: u64) {
        let finished = {
            let mut waiting = self.states_waiting.borrow_mut();
            waiting.remove(&instance_id) && waiting.is_empty()
        };
        if finished && self.states_deadline.take().is_some() {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        }
    }

    fn tick_remote(&self, now: Instant) {
        if let Some(deadline) = self.states_deadline.get()
            && now >= deadline
        {
            self.states_deadline.set(None);
            self.states_waiting.borrow_mut().clear();
            log::warn!("Some plugin processes did not report their state in time");
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        }
        let due: Vec<u64> = self
            .remote
            .borrow()
            .iter()
            .filter(|(_, r)| r.process.is_none() && r.respawn_at.is_some_and(|t| now >= t))
            .map(|(id, _)| *id)
            .collect();
        for id in due {
            let parts = self.remote.borrow_mut().get_mut(&id).map(|r| {
                r.respawn_at = None;
                let deadline = now + RELINK_TIMEOUT_RECONNECT;
                let links: Vec<PendingRelink> = r
                    .links
                    .iter()
                    .cloned()
                    .map(|mut l| {
                        l.deadline = deadline;
                        l
                    })
                    .collect();
                (copy_request(&r.req), links, r.deaths.clone(), r.lost.clone())
            });
            if let Some((req, links, deaths, lost)) = parts {
                self.spawn_remote(req, links, deaths, lost);
            }
        }
        if self.remote.borrow().is_empty()
            || now.duration_since(self.last_remote_links.get()) < REMOTE_LINK_SNAPSHOT_INTERVAL
        {
            return;
        }
        self.last_remote_links.set(now);
        let live: Vec<u64> = self
            .remote
            .borrow()
            .iter()
            .filter(|(_, r)| r.node_id.is_some())
            .map(|(id, _)| *id)
            .collect();
        for id in live {
            let links: Vec<PendingRelink> = self
                .plugin_links(id, false, now)
                .into_iter()
                .map(|(_, r)| r)
                .collect();
            if let Some(r) = self.remote.borrow_mut().get_mut(&id) {
                r.links = links;
            }
        }
    }

    fn set_owned_node(&self, key: String, spec: Option<OwnedNodeSpec>) {
        let mut owned = self.owned.borrow_mut();
        if let (Some(new), Some((old, _))) = (&spec, owned.get(&key))
            && new == old
        {
            return;
        }
        if owned.remove(&key).is_some() {
            log::info!("Owned node removed: {}", key);
        }
        let Some(spec) = spec else { return };
        match OwnedNode::create(&self.context, &self.core, &spec) {
            Ok(node) => {
                owned.insert(key, (spec, node));
            }
            Err(e) => {
                log::error!("Owned node {}: {}", key, e);
                let _ = self.event_tx.send(PwEvent::Error(e));
            }
        }
    }

    fn queue_op(&self, op: InternalOp) {
        self.pending_ops.borrow_mut().push_back(op);
    }

    fn set_learn_mode_all(&self, enabled: bool) {
        for filter in self.lv2_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.clap_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.vst3_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.vst2_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
        for filter in self.ladspa_filters.borrow().values() {
            filter.set_learn_mode(enabled);
        }
    }

    fn patch_queued_add(&self, instance_id: u64, f: impl FnOnce(&mut AddRequest)) {
        let mut ops = self.pending_ops.borrow_mut();
        let queued = ops.iter_mut().rev().find_map(|op| match op {
            InternalOp::AddPlugin(req) if req.instance_id == instance_id => Some(req),
            _ => None,
        });
        match queued {
            Some(req) => f(req),
            None => log::debug!("Instance {} is not loaded; command ignored", instance_id),
        }
    }

    fn skip_plugin(&self, instance_id: u64, reason: &str) {
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginSkipped { instance_id }));
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::PluginError {
                instance_id: Some(instance_id),
                message: format!(
                    "{}. It was skipped for this session; its saved settings are kept.",
                    reason
                ),
                fatal: false,
            }));
    }

    fn handle_op(&self, op: InternalOp) {
        match op {
            InternalOp::Connect {
                output_port_id,
                input_port_id,
            } => {
                let now = Instant::now();
                let mut requested = self.requested_links.borrow_mut();
                requested.retain(|_, at| now.duration_since(*at) < LINK_REQUEST_GRACE);
                let ports = (output_port_id, input_port_id);
                if requested.contains_key(&ports)
                    || self
                        .graph
                        .find_link(output_port_id, input_port_id)
                        .is_some()
                {
                    log::debug!(
                        "Link {} -> {} already exists or is pending; not creating it again",
                        output_port_id,
                        input_port_id
                    );
                    return;
                }
                requested.insert(ports, now);
                drop(requested);
                create_link(&self.graph, &self.core, output_port_id, input_port_id);
            }
            InternalOp::Disconnect {
                link_id,
                output_port_id,
                input_port_id,
            } => {
                self.requested_links
                    .borrow_mut()
                    .remove(&(output_port_id, input_port_id));
                match self.graph.get_link(link_id) {
                    Some(l)
                        if l.output_port_id == output_port_id
                            && l.input_port_id == input_port_id =>
                    {
                        self.registry.destroy_global(link_id);
                    }
                    Some(_) => log::warn!(
                        "Not destroying link {}: the ID now refers to a different link",
                        link_id
                    ),
                    None => log::debug!("Link {} already gone", link_id),
                }
            }
            InternalOp::AddPlugin(req) => {
                if self.runs_remotely(&req.plugin_uri) {
                    self.spawn_remote(*req, Vec::new(), Vec::new(), Vec::new());
                    return;
                }
                self.add_plugin(&req);
            }
            InternalOp::RemovePlugin { instance_id } => {
                if let Some(r) = self.remote.borrow_mut().remove(&instance_id)
                    && let Some(process) = r.process
                {
                    process.quit();
                }
                crate::plugin::cpu_stats::global_cpu_tracker().unregister(instance_id);
                self.remote_states_done(instance_id);
                self.remove_plugin(instance_id);
                self.restart_guards.borrow_mut().remove(&instance_id);
                self.silenced.borrow_mut().remove(&instance_id);
                self.relinks.borrow_mut().retain(|r| {
                    r.output.instance_id != Some(instance_id)
                        && r.input.instance_id != Some(instance_id)
                });
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::PluginRemoved { instance_id }));
            }
            InternalOp::OpenPluginUI { instance_id } => self.open_plugin_ui(instance_id),
            InternalOp::ClosePluginUI { instance_id } => {
                if !self.is_non_lv2_instance(instance_id) {
                    let _ = crate::lv2::ui::close_plugin_ui(instance_id);
                }
                crate::clap::ui::close_clap_gui(instance_id, &self.event_tx);
                crate::vst3::ui::close_vst3_gui(instance_id, &self.event_tx);
                crate::vst2::ui::close_vst2_gui(instance_id, &self.event_tx);
            }
        }
    }

    fn tick(&self) {
        let now = Instant::now();
        if !self.isolated {
            self.poll_hw(now);
        }
        self.tick_remote(now);

        self.drain_filter_events();
        self.report_param_changes(now);
        if now.duration_since(self.last_label_report.get()) >= Duration::from_secs(1) {
            self.last_label_report.set(now);
            for (&instance_id, instance) in self.lv2_instances.borrow().iter() {
                let inst = instance.borrow();
                if crate::lv2::atom_state::is_lsp_mixer(&inst.plugin_uri)
                    && let Some(lv2_state) = unsafe { inst.save_state() }
                {
                    let _ = self
                        .event_tx
                        .send(PwEvent::Plugin(PluginEvent::PluginStateSaved {
                            instance_id,
                            lv2_state,
                            blob: None,
                        }));
                }
            }
        }
        self.release_lv2_zombies();
        self.check_sample_rates(now);

        let quick_ops: Vec<InternalOp> = {
            let mut ops = self.pending_ops.borrow_mut();
            let mut quick = Vec::new();
            let mut rest = VecDeque::with_capacity(ops.len());
            let mut busy: HashSet<u64> = HashSet::new();
            for op in ops.drain(..) {
                match op {
                    InternalOp::Connect { .. } | InternalOp::Disconnect { .. } => quick.push(op),
                    InternalOp::OpenPluginUI { instance_id }
                    | InternalOp::ClosePluginUI { instance_id }
                        if !busy.contains(&instance_id) =>
                    {
                        quick.push(op)
                    }
                    InternalOp::AddPlugin(ref req) => {
                        busy.insert(req.instance_id);
                        rest.push_back(op);
                    }
                    InternalOp::RemovePlugin { instance_id } => {
                        busy.insert(instance_id);
                        rest.push_back(op);
                    }
                    other => rest.push_back(other),
                }
            }
            *ops = rest;
            quick
        };
        for op in quick_ops {
            self.handle_op(op);
        }

        self.resolve_relinks(now);

        if now.duration_since(self.last_op_time.get()) >= self.operation_cooldown {
            let ready = !self.pending_ops.borrow().is_empty();
            if ready {
                let op = self.pending_ops.borrow_mut().pop_front();
                if let Some(op) = op {
                    self.last_op_time.set(now);
                    self.handle_op(op);
                }
            }
        }

        self.pump_plugin_hosts(now);

        if self.changes_pending.replace(false) {
            let _ = self.event_tx.send(PwEvent::BatchComplete);
        }
    }

    fn pump_plugin_hosts(&self, now: Instant) {
        crate::clap::ui::idle();
        crate::vst3::ui::idle();
        crate::vst2::ui::idle();

        let mut parked: Vec<u64> = Vec::new();
        let clap: Vec<(u64, Rc<RefCell<crate::clap::host::ClapPluginInstance>>)> = self
            .clap_instances
            .borrow()
            .iter()
            .map(|(id, inst)| (*id, inst.clone()))
            .collect();
        for (id, inst) in clap {
            let mut i = inst.borrow_mut();
            i.idle();
            if i.needs_restart() {
                i.restart();
            }
            if i.is_parked() {
                parked.push(id);
            }
        }
        let vst3: Vec<(u64, Rc<RefCell<crate::vst3::host::Vst3PluginInstance>>)> = self
            .vst3_instances
            .borrow()
            .iter()
            .map(|(id, inst)| (*id, inst.clone()))
            .collect();
        for (id, inst) in vst3 {
            let mut i = inst.borrow_mut();
            i.idle();
            if i.needs_restart() {
                i.restart();
            }
            if i.is_parked() {
                parked.push(id);
            }
        }
        let vst2: Vec<(u64, Rc<RefCell<crate::vst2::host::Vst2PluginInstance>>)> = self
            .vst2_instances
            .borrow()
            .iter()
            .map(|(id, inst)| (*id, inst.clone()))
            .collect();
        for (id, inst) in vst2 {
            let i = inst.borrow();
            i.idle();
            if i.needs_restart() {
                i.restart();
            }
            if i.is_parked() {
                parked.push(id);
            }
        }

        for id in parked {
            self.reload_parked(id, now);
        }
    }

    fn reload_parked(&self, instance_id: u64, now: Instant) {
        if self.silenced.borrow().contains(&instance_id) {
            return;
        }
        let allowed = self
            .restart_guards
            .borrow_mut()
            .entry(instance_id)
            .or_default()
            .allow(now);
        if !allowed {
            self.silenced.borrow_mut().insert(instance_id);
            let name = self
                .meta
                .borrow()
                .get(&instance_id)
                .map(|m| m.display_name.clone())
                .unwrap_or_default();
            log::error!(
                "'{}' (instance {}) keeps changing its audio layout after reloads; leaving it silenced",
                name,
                instance_id
            );
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginError {
                    instance_id: Some(instance_id),
                    message: "It keeps changing its audio layout right after being reloaded. \
                          It has been silenced; remove and re-add it to try again."
                        .to_string(),
                    fatal: false,
                }));
            return;
        }
        log::info!(
            "Instance {} needs a reload after a failed restart",
            instance_id
        );
        self.reload_plugin(instance_id, self.current_rate(), now);
    }

    fn report_param_changes(&self, now: Instant) {
        if now.duration_since(self.last_param_report.get()) < PARAM_REPORT_INTERVAL {
            return;
        }
        self.last_param_report.set(now);

        let mut current: Vec<(u64, Vec<(usize, f32)>)> = Vec::new();
        for (id, inst) in self.lv2_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.borrow().port_updates)));
        }
        for (id, inst) in self.clap_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.borrow().port_updates)));
        }
        for (id, inst) in self.vst3_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.borrow().port_updates)));
        }
        for (id, inst) in self.vst2_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.borrow().port_updates)));
        }
        for (id, inst) in self.ladspa_instances.borrow().iter() {
            current.push((*id, slot_values(&inst.borrow().port_updates)));
        }

        let mut reported = self.reported_params.borrow_mut();
        for (instance_id, values) in current {
            let Some(prev) = reported.get_mut(&instance_id) else {
                reported.insert(instance_id, values);
                continue;
            };
            for (port_index, value) in diff_params(prev, &values) {
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::ParameterChanged {
                        instance_id,
                        port_index,
                        value,
                    }));
            }
        }
    }

    fn release_lv2_zombies(&self) {
        if self.lv2_zombies.borrow().is_empty() {
            return;
        }
        let zombies = std::mem::take(&mut *self.lv2_zombies.borrow_mut());
        let (done, keep): (Vec<Lv2Zombie>, Vec<Lv2Zombie>) =
            zombies.into_iter().partition(|z| z.pending.is_done());
        self.lv2_zombies.borrow_mut().extend(keep);
        if !done.is_empty() {
            log::info!(
                "Freeing {} LV2 instance(s) whose UI has now closed",
                done.len()
            );
        }
        drop(done);
    }

    fn drain_filter_events(&self) {
        for filter in self.lv2_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.clap_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.vst3_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.vst2_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
        for filter in self.ladspa_filters.borrow().values() {
            filter.drain_events(&self.event_tx);
        }
    }

    fn add_plugin(&self, req: &AddRequest) -> bool {
        let sr = req.sample_rate.unwrap_or_else(|| self.current_rate()) as f64;
        let result =
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match req.format.as_str() {
                "CLAP" => self.instantiate_clap(req, sr),
                "VST3" => self.instantiate_vst3(req, sr),
                "VST2" => self.instantiate_vst2(req, sr),
                "LADSPA" => self.instantiate_ladspa(req, sr),
                _ => self.instantiate_lv2(req, sr),
            }));

        let error = match result {
            Ok(Ok(())) => None,
            Ok(Err(msg)) => Some(msg),
            Err(panic_info) => {
                let panic_msg = if let Some(s) = panic_info.downcast_ref::<&str>() {
                    s.to_string()
                } else if let Some(s) = panic_info.downcast_ref::<String>() {
                    s.clone()
                } else {
                    "unknown panic".to_string()
                };
                Some(format!(
                    "Plugin panicked during instantiation: {}",
                    panic_msg
                ))
            }
        };
        if let Some(message) = error {
            log::error!(
                "{} plugin '{}' ({}): {}",
                req.format,
                req.display_name,
                req.plugin_uri,
                message
            );
            self.skip_plugin(req.instance_id, &message);
            return false;
        }

        self.meta.borrow_mut().insert(
            req.instance_id,
            PluginMeta {
                plugin_uri: req.plugin_uri.clone(),
                display_name: req.display_name.clone(),
                format: req.format.clone(),
                scan_info: req.scan_info.clone(),
                stable_id: req.stable_id.clone(),
            },
        );
        if let Some(params) = self.instance_parameters(req.instance_id) {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::ParametersDescribed {
                    instance_id: req.instance_id,
                    params,
                }));
        }
        self.rebuild_resolved_mappings();
        log::info!(
            "{} filter created for instance {} at {} Hz, waiting for node ID...",
            req.format,
            req.instance_id,
            sr
        );
        true
    }

    fn instantiate_lv2(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let (world, lilv_plugin) = crate::lv2::find_in_thread_world(&req.plugin_uri)
            .ok_or_else(|| format!("Plugin not found: {}", req.plugin_uri))?;
        let plugin_info = build_plugin_info(&world, &lilv_plugin)
            .ok_or_else(|| format!("Failed to parse plugin info: {}", req.plugin_uri))?;

        let mut inst = unsafe {
            crate::lv2::host::Lv2PluginInstance::new(
                &world,
                &lilv_plugin,
                &plugin_info,
                sr,
                self.quantum.get(),
                &self.urid_mapper,
            )
        }
        .ok_or_else(|| format!("Failed to instantiate plugin: {}", req.plugin_uri))?;

        if !req.stable_id.is_empty() {
            inst.set_state_scope(&req.stable_id);
        }
        if !req.lv2_state.is_empty() && inst.has_state_interface() {
            log::info!(
                "LV2 state: restoring {} entries for '{}'",
                req.lv2_state.len(),
                req.display_name
            );
            unsafe {
                inst.restore_state(&req.lv2_state);
            }
        }
        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let has_midi_in = plugin_info
            .ports
            .iter()
            .any(|p| p.port_type == crate::plugin::types::PluginPortType::AtomInput);
        let midi_outputs = inst.midi_output_names.clone();
        let instance_rc = Rc::new(RefCell::new(inst));

        let filter_config = crate::lv2::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: plugin_info.audio_inputs,
            audio_outputs: plugin_info.audio_outputs,
            has_midi_in,
            midi_outputs,
            enabled: req.enabled,
            midi_ports: true,
        };
        let filter = crate::lv2::filter::Lv2FilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create filter node: {}", e))?;

        self.lv2_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.lv2_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    fn instantiate_clap(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::clap::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("CLAP plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::clap::host::ClapPluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                req.plugin_state.as_deref(),
            )
        }
        .ok_or_else(|| format!("Failed to instantiate CLAP plugin: {}", req.plugin_uri))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::clap::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: inst.midi_output_names.clone(),
            enabled: req.enabled,
            midi_ports: true,
        };
        let instance_rc = Rc::new(RefCell::new(inst));
        let filter = crate::clap::filter::ClapFilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create CLAP filter node: {}", e))?;

        self.clap_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.clap_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    fn instantiate_vst3(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::vst3::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("VST3 plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::vst3::host::Vst3PluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                req.plugin_state.as_deref(),
            )
        }
        .ok_or_else(|| format!("Failed to instantiate VST3 plugin: {}", req.plugin_uri))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::vst3::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: inst.midi_output_names.clone(),
            enabled: req.enabled,
            midi_ports: true,
        };
        let instance_rc = Rc::new(RefCell::new(inst));
        let filter = crate::vst3::filter::Vst3FilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create VST3 filter node: {}", e))?;

        self.vst3_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.vst3_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    fn instantiate_vst2(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::vst2::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("VST2 plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::vst2::host::Vst2PluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                req.plugin_state.as_deref(),
            )
        }
        .ok_or_else(|| format!("Failed to instantiate VST2 plugin: {}", req.plugin_uri))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::vst2::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: Vec::new(),
            enabled: req.enabled,
            midi_ports: true,
        };
        let instance_rc = Rc::new(RefCell::new(inst));
        let filter = crate::vst2::filter::Vst2FilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create VST2 filter node: {}", e))?;

        self.vst2_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.vst2_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        Ok(())
    }

    fn instantiate_ladspa(&self, req: &AddRequest, sr: f64) -> Result<(), String> {
        let info = req
            .scan_info
            .clone()
            .or_else(|| crate::ladspa::scanner::cached_plugin(&req.plugin_uri))
            .ok_or_else(|| format!("LADSPA plugin not found: {}", req.plugin_uri))?;
        let inst = unsafe {
            crate::ladspa::host::LadspaPluginInstance::new(
                &info.library_path,
                &req.plugin_uri,
                &info,
                sr,
                None,
            )
        }
        .ok_or_else(|| format!("Failed to instantiate LADSPA plugin: {}", req.plugin_uri))?;

        for &(port_index, value) in &req.params {
            inst.set_parameter(port_index, value);
        }
        if req.bypassed {
            inst.set_bypassed(true);
        }

        let filter_config = crate::ladspa::filter::FilterConfig {
            instance_id: req.instance_id,
            display_name: req.display_name.clone(),
            audio_inputs: inst.audio_input_channels,
            audio_outputs: inst.audio_output_channels,
            has_midi_in: inst.has_midi_in,
            midi_outputs: Vec::new(),
            midi_ports: !crate::ladspa::builtin::is_builtin_uri(&req.plugin_uri),
            enabled: req.enabled,
        };
        let meter_levels = crate::ladspa::builtin::meter_channels(&req.plugin_uri)
            .map(|_| inst.port_updates.clone());
        let instance_rc = Rc::new(RefCell::new(inst));
        let filter = crate::ladspa::filter::LadspaFilterNode::new(
            &self.core,
            filter_config,
            instance_rc.clone(),
            self.event_tx.clone(),
        )
        .map_err(|e| format!("Failed to create LADSPA filter node: {}", e))?;

        self.ladspa_instances
            .borrow_mut()
            .insert(req.instance_id, instance_rc);
        self.ladspa_filters
            .borrow_mut()
            .insert(req.instance_id, filter);
        if let Some(updates) = meter_levels {
            crate::ladspa::builtin::register(req.instance_id, updates);
        }
        Ok(())
    }

    fn remove_plugin(&self, instance_id: u64) -> bool {
        let found = if self.lv2_instances.borrow().contains_key(&instance_id) {
            let ui = crate::lv2::ui::close_plugin_ui(instance_id);
            let filter = self.lv2_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.lv2_instances.borrow_mut().remove(&instance_id);
            match (ui, inst) {
                (crate::lv2::ui::UiCloseStatus::Pending(pending), Some(instance)) => {
                    log::warn!(
                        "Keeping LV2 instance {} alive until its UI has closed",
                        instance_id
                    );
                    self.lv2_zombies.borrow_mut().push(Lv2Zombie {
                        _instance: instance,
                        pending,
                    });
                }
                (_, inst) => drop(inst),
            }
            true
        } else if self.clap_instances.borrow().contains_key(&instance_id) {
            crate::clap::ui::close_clap_gui(instance_id, &self.event_tx);
            let filter = self.clap_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.clap_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else if self.vst3_instances.borrow().contains_key(&instance_id) {
            crate::vst3::ui::close_vst3_gui(instance_id, &self.event_tx);
            let filter = self.vst3_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.vst3_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else if self.vst2_instances.borrow().contains_key(&instance_id) {
            crate::vst2::ui::close_vst2_gui(instance_id, &self.event_tx);
            let filter = self.vst2_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.vst2_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else if self.ladspa_instances.borrow().contains_key(&instance_id) {
            crate::ladspa::builtin::unregister(instance_id);
            let filter = self.ladspa_filters.borrow_mut().remove(&instance_id);
            drop(filter);
            let inst = self.ladspa_instances.borrow_mut().remove(&instance_id);
            drop(inst);
            true
        } else {
            false
        };
        self.meta.borrow_mut().remove(&instance_id);
        self.reported_params.borrow_mut().remove(&instance_id);
        self.last_lv2_state.borrow_mut().remove(&instance_id);
        found
    }

    fn is_non_lv2_instance(&self, instance_id: u64) -> bool {
        self.clap_instances.borrow().contains_key(&instance_id)
            || self.vst3_instances.borrow().contains_key(&instance_id)
            || self.vst2_instances.borrow().contains_key(&instance_id)
            || self.ladspa_instances.borrow().contains_key(&instance_id)
    }

    fn remember_lv2_state(&self, req: &AddRequest) {
        if !req.lv2_state.is_empty() {
            self.last_lv2_state
                .borrow_mut()
                .insert(req.instance_id, req.lv2_state.clone());
        }
    }

    fn instance_parameters(
        &self,
        instance_id: u64,
    ) -> Option<Vec<crate::plugin::types::ParameterValue>> {
        if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
            return Some(inst.borrow().get_parameters());
        }
        if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
            return Some(inst.borrow().get_parameters());
        }
        if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
            return Some(inst.borrow().get_parameters());
        }
        if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
            return Some(inst.borrow().get_parameters());
        }
        self.ladspa_instances
            .borrow()
            .get(&instance_id)
            .map(|inst| inst.borrow().get_parameters())
    }

    fn snapshot_plugin(&self, instance_id: u64) -> Option<AddRequest> {
        let meta = self.meta.borrow().get(&instance_id).cloned()?;
        let (lv2_state, plugin_state, params, bypassed) =
            if let Some(inst) = self.lv2_instances.borrow().get(&instance_id) {
                let inst = inst.borrow();
                let state = if inst.has_state_interface() {
                    match unsafe { inst.save_state() } {
                        Some(state) => {
                            self.last_lv2_state
                                .borrow_mut()
                                .insert(instance_id, state.clone());
                            state
                        }
                        None => {
                            log::warn!(
                                "LV2 state save failed for instance {}; keeping last good state",
                                instance_id
                            );
                            self.last_lv2_state
                                .borrow()
                                .get(&instance_id)
                                .cloned()
                                .unwrap_or_default()
                        }
                    }
                } else {
                    Vec::new()
                };
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (state, None, params, inst.is_bypassed())
            } else if let Some(inst) = self.clap_instances.borrow().get(&instance_id) {
                let inst = inst.borrow();
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), inst.get_state(), params, inst.is_bypassed())
            } else if let Some(inst) = self.vst3_instances.borrow().get(&instance_id) {
                let inst = inst.borrow();
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), inst.get_state(), params, inst.is_bypassed())
            } else if let Some(inst) = self.vst2_instances.borrow().get(&instance_id) {
                let inst = inst.borrow();
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), inst.get_state(), params, inst.is_bypassed())
            } else {
                let ladspa_instances = self.ladspa_instances.borrow();
                let inst = ladspa_instances.get(&instance_id)?;
                let inst = inst.borrow();
                let params = inst
                    .get_parameters()
                    .iter()
                    .map(|p| (p.port_index, p.value))
                    .collect();
                (Vec::new(), None, params, inst.is_bypassed())
            };

        let enabled = self.plugin_enabled(instance_id);
        Some(AddRequest {
            plugin_uri: meta.plugin_uri,
            instance_id,
            display_name: meta.display_name,
            format: meta.format,
            scan_info: meta.scan_info,
            stable_id: meta.stable_id,
            lv2_state,
            plugin_state,
            params,
            bypassed,
            enabled,
            sample_rate: None,
        })
    }

    fn plugin_enabled(&self, instance_id: u64) -> bool {
        if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else if let Some(f) = self.ladspa_filters.borrow().get(&instance_id) {
            f.is_enabled()
        } else {
            true
        }
    }

    fn plugin_node_id(&self, instance_id: u64) -> Option<ObjectId> {
        if let Some(r) = self.remote.borrow().get(&instance_id) {
            return r.node_id;
        }
        let id = if let Some(f) = self.lv2_filters.borrow().get(&instance_id) {
            f.node_id()
        } else if let Some(f) = self.clap_filters.borrow().get(&instance_id) {
            f.node_id()
        } else if let Some(f) = self.vst3_filters.borrow().get(&instance_id) {
            f.node_id()
        } else if let Some(f) = self.vst2_filters.borrow().get(&instance_id) {
            f.node_id()
        } else {
            self.ladspa_filters.borrow().get(&instance_id)?.node_id()
        };
        (id != 0 && id != u32::MAX).then_some(id)
    }

    fn instance_for_node(&self, node_id: ObjectId) -> Option<u64> {
        if let Some(id) = self
            .remote
            .borrow()
            .iter()
            .find(|(_, r)| r.node_id == Some(node_id))
            .map(|(id, _)| *id)
        {
            return Some(id);
        }
        let ids: Vec<u64> = self.meta.borrow().keys().copied().collect();
        ids.into_iter()
            .find(|&id| self.plugin_node_id(id) == Some(node_id))
    }

    fn plugin_links(
        &self,
        instance_id: u64,
        keep_node_ids: bool,
        deadline: Instant,
    ) -> Vec<(ObjectId, PendingRelink)> {
        let Some(node_id) = self.plugin_node_id(instance_id) else {
            return Vec::new();
        };
        let end = |node_id: ObjectId, port_id: ObjectId| -> Option<RelinkEnd> {
            let node = self.graph.get_node(node_id)?;
            let port = self.graph.get_port(port_id)?;
            Some(RelinkEnd {
                instance_id: self.instance_for_node(node_id),
                node_id: if keep_node_ids { node_id } else { u32::MAX },
                node_name: node.name,
                port_name: port.name,
            })
        };
        self.graph
            .get_all_links()
            .into_iter()
            .filter(|l| l.output_node_id == node_id || l.input_node_id == node_id)
            .filter_map(|l| {
                Some((
                    l.id,
                    PendingRelink {
                        output: end(l.output_node_id, l.output_port_id)?,
                        input: end(l.input_node_id, l.input_port_id)?,
                        deadline,
                    },
                ))
            })
            .collect()
    }

    fn resolve_end(&self, end: &RelinkEnd, direction: PortDirection) -> Option<ObjectId> {
        let node_id = match end.instance_id {
            Some(iid) => self.plugin_node_id(iid)?,
            None => match self.graph.get_node(end.node_id) {
                Some(n) if n.name == end.node_name => n.id,
                _ => self.graph.find_node_id_by_name(&end.node_name)?,
            },
        };
        let ports = match direction {
            PortDirection::Output => self.graph.get_output_ports(node_id),
            PortDirection::Input => self.graph.get_input_ports(node_id),
        };
        ports
            .into_iter()
            .find(|p| p.name == end.port_name)
            .map(|p| p.id)
    }

    fn resolve_relinks(&self, now: Instant) {
        if self.relinks.borrow().is_empty() {
            return;
        }
        let relinks = std::mem::take(&mut *self.relinks.borrow_mut());
        let mut keep = Vec::new();
        for r in relinks {
            let out = self.resolve_end(&r.output, PortDirection::Output);
            let inp = self.resolve_end(&r.input, PortDirection::Input);
            match (out, inp) {
                (Some(out), Some(inp)) => {
                    if self.graph.find_link(out, inp).is_none() {
                        log::info!(
                            "Re-linking {}:{} -> {}:{}",
                            r.output.node_name,
                            r.output.port_name,
                            r.input.node_name,
                            r.input.port_name
                        );
                        create_link(&self.graph, &self.core, out, inp);
                    }
                }
                _ if now >= r.deadline => {
                    log::warn!(
                        "Giving up re-linking {}:{} -> {}:{}",
                        r.output.node_name,
                        r.output.port_name,
                        r.input.node_name,
                        r.input.port_name
                    );
                }
                _ => keep.push(r),
            }
        }
        self.relinks.borrow_mut().extend(keep);
    }

    fn check_sample_rates(&self, now: Instant) {
        let mut mismatched: Vec<(u64, u32)> = Vec::new();
        let mut check = |id: u64, graph_rate: u32, instance_rate: f64| {
            if graph_rate == 0 {
                return;
            }
            self.live_rate.set(graph_rate);
            if instance_rate.round() as u32 != graph_rate {
                mismatched.push((id, graph_rate));
            }
        };
        for (id, f) in self.lv2_filters.borrow().iter() {
            if let Some(inst) = self.lv2_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.borrow().sample_rate);
            }
        }
        for (id, f) in self.clap_filters.borrow().iter() {
            if let Some(inst) = self.clap_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.borrow().sample_rate);
            }
        }
        for (id, f) in self.vst3_filters.borrow().iter() {
            if let Some(inst) = self.vst3_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.borrow().sample_rate);
            }
        }
        for (id, f) in self.vst2_filters.borrow().iter() {
            if let Some(inst) = self.vst2_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.borrow().sample_rate);
            }
        }
        for (id, f) in self.ladspa_filters.borrow().iter() {
            if let Some(inst) = self.ladspa_instances.borrow().get(id) {
                check(*id, f.graph_rate(), inst.borrow().sample_rate);
            }
        }

        for (id, rate) in mismatched {
            if let Some(last) = self.last_reload.borrow().get(&id)
                && now.duration_since(*last) < MIN_RELOAD_INTERVAL
            {
                continue;
            }
            self.last_reload.borrow_mut().insert(id, now);
            self.reload_plugin(id, rate, now);
        }
    }

    fn reload_plugin(&self, instance_id: u64, rate: u32, now: Instant) {
        let Some(mut req) = self.snapshot_plugin(instance_id) else {
            return;
        };
        log::info!(
            "Reloading '{}' (instance {}) at {} Hz",
            req.display_name,
            instance_id,
            rate
        );
        req.sample_rate = Some(rate);
        let relinks = self.plugin_links(instance_id, true, now + RELINK_TIMEOUT_RELOAD);

        self.remove_plugin(instance_id);
        if self.add_plugin(&req) {
            self.remember_lv2_state(&req);
            self.relinks
                .borrow_mut()
                .extend(relinks.into_iter().map(|(_, r)| r));
        }
    }

    fn reload_plugin_with_state(
        &self,
        instance_id: u64,
        lv2_state: Vec<crate::lv2::state::StateEntry>,
        params: Vec<(usize, f32)>,
    ) {
        let Some(mut req) = self.snapshot_plugin(instance_id) else {
            self.patch_queued_add(instance_id, |req| {
                req.lv2_state = lv2_state;
                for (port_index, value) in params {
                    upsert_param(&mut req.params, port_index, value);
                }
            });
            return;
        };
        log::info!(
            "Applying preset state to '{}' (instance {})",
            req.display_name,
            instance_id
        );
        req.lv2_state = lv2_state;
        for (port_index, value) in params {
            upsert_param(&mut req.params, port_index, value);
        }
        let relinks = self.plugin_links(instance_id, true, Instant::now() + RELINK_TIMEOUT_RELOAD);
        self.remove_plugin(instance_id);
        if self.add_plugin(&req) {
            self.remember_lv2_state(&req);
            self.relinks
                .borrow_mut()
                .extend(relinks.into_iter().map(|(_, r)| r));
        }
    }

    fn teardown_all(&self) -> (Vec<AddRequest>, Vec<PendingRelink>) {
        let mut ids: Vec<u64> = self.meta.borrow().keys().copied().collect();
        ids.sort_unstable();

        let mut removed: HashSet<u64> = HashSet::new();
        let mut queued_adds: Vec<AddRequest> = Vec::new();
        for op in self.pending_ops.borrow_mut().drain(..) {
            match op {
                InternalOp::RemovePlugin { instance_id } => {
                    removed.insert(instance_id);
                    queued_adds.retain(|r| r.instance_id != instance_id);
                }
                InternalOp::AddPlugin(req) => {
                    queued_adds.push(*req);
                }
                _ => {}
            }
        }

        let far = Instant::now() + RELINK_TIMEOUT_RECONNECT;
        let mut seen_links = HashSet::new();
        let mut relinks: Vec<PendingRelink> = Vec::new();
        for &id in &ids {
            if removed.contains(&id) {
                continue;
            }
            for (link_id, r) in self.plugin_links(id, false, far) {
                if seen_links.insert(link_id) {
                    relinks.push(r);
                }
            }
        }
        for mut r in self.relinks.borrow_mut().drain(..) {
            r.output.node_id = u32::MAX;
            r.input.node_id = u32::MAX;
            relinks.push(r);
        }

        let mut plugins: Vec<AddRequest> = ids
            .iter()
            .filter(|id| !removed.contains(id))
            .filter_map(|&id| self.snapshot_plugin(id))
            .collect();
        for (id, r) in std::mem::take(&mut *self.remote.borrow_mut()) {
            if let Some(process) = r.process {
                process.quit();
            }
            crate::plugin::cpu_stats::global_cpu_tracker().unregister(id);
            if removed.contains(&id) {
                continue;
            }
            for mut link in r.links {
                link.output.node_id = u32::MAX;
                link.input.node_id = u32::MAX;
                link.deadline = far;
                relinks.push(link);
            }
            plugins.push(copy_request(&r.req));
        }
        self.states_waiting.borrow_mut().clear();
        self.states_deadline.set(None);
        plugins.extend(queued_adds);

        for id in ids {
            self.remove_plugin(id);
            if removed.contains(&id) {
                let _ = self
                    .event_tx
                    .send(PwEvent::Plugin(PluginEvent::PluginRemoved {
                        instance_id: id,
                    }));
            }
        }
        (plugins, relinks)
    }

    fn send_plugin_states(&self) {
        for (&instance_id, inst) in self.lv2_instances.borrow().iter() {
            let inst = inst.borrow();
            let lv2_state = if inst.has_state_interface() {
                match unsafe { inst.save_state() } {
                    Some(state) => {
                        self.last_lv2_state
                            .borrow_mut()
                            .insert(instance_id, state.clone());
                        state
                    }
                    None => {
                        log::warn!("LV2 state save failed for instance {}", instance_id);
                        continue;
                    }
                }
            } else {
                Vec::new()
            };
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStateSaved {
                    instance_id,
                    lv2_state,
                    blob: None,
                }));
        }
        let blobs: Vec<(u64, Option<Vec<u8>>)> = self
            .clap_instances
            .borrow()
            .iter()
            .map(|(&id, inst)| (id, inst.borrow().get_state()))
            .chain(
                self.vst3_instances
                    .borrow()
                    .iter()
                    .map(|(&id, inst)| (id, inst.borrow().get_state())),
            )
            .chain(
                self.vst2_instances
                    .borrow()
                    .iter()
                    .map(|(&id, inst)| (id, inst.borrow().get_state())),
            )
            .collect();
        for (instance_id, blob) in blobs {
            if blob.is_none() {
                continue;
            }
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStateSaved {
                    instance_id,
                    lv2_state: Vec::new(),
                    blob,
                }));
        }
        let running: Vec<u64> = self
            .remote
            .borrow()
            .iter()
            .filter(|(_, r)| r.process.is_some() && r.node_id.is_some())
            .map(|(id, _)| *id)
            .collect();
        if running.is_empty() && self.states_waiting.borrow().is_empty() {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
            return;
        }
        for &id in &running {
            self.send_remote(id, &PwCommand::RequestPluginStates);
        }
        self.states_waiting.borrow_mut().extend(running);
        if self.states_waiting.borrow().is_empty() {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::PluginStatesDone));
        } else {
            self.states_deadline
                .set(Some(Instant::now() + REMOTE_STATES_TIMEOUT));
        }
    }

    fn open_plugin_ui(&self, instance_id: u64) {
        if let Some(instance) = self.lv2_instances.borrow().get(&instance_id) {
            let inst = instance.borrow();
            let plugin_uri = inst.plugin_uri.clone();
            let port_updates = inst.port_updates.clone();
            let control_values: Vec<(usize, f32)> = inst
                .get_parameters()
                .iter()
                .map(|p| (p.port_index, p.value))
                .collect();
            let lv2_handle = inst.lv2_handle_ptr();
            let extension_data_fn = inst.extension_data_fn();
            drop(inst);
            crate::lv2::ui::open_plugin_ui(
                &plugin_uri,
                instance_id,
                self.cmd_tx.clone(),
                self.event_tx.clone(),
                control_values,
                port_updates,
                self.urid_mapper.clone(),
                lv2_handle,
                extension_data_fn,
            );
        } else if let Some(instance) = self.clap_instances.borrow().get(&instance_id) {
            let inst = instance.borrow();
            let plugin_ptr = inst.plugin_ptr();
            let display_name = inst.display_name.clone();
            drop(inst);
            unsafe {
                crate::clap::ui::open_clap_gui(
                    plugin_ptr,
                    instance_id,
                    &display_name,
                    &self.event_tx,
                    &self.cmd_tx,
                );
            }
        } else if let Some(instance) = self.vst3_instances.borrow().get(&instance_id) {
            let inst = instance.borrow();
            let controller_ptr = inst.controller_ptr();
            let display_name = inst.display_name.clone();
            drop(inst);
            unsafe {
                crate::vst3::ui::open_vst3_gui(
                    controller_ptr,
                    instance_id,
                    &display_name,
                    &self.event_tx,
                    &self.cmd_tx,
                );
            }
        } else if let Some(instance) = self.vst2_instances.borrow().get(&instance_id) {
            let inst = instance.borrow();
            let effect_ptr = inst.effect_ptr();
            let display_name = inst.display_name.clone();
            drop(inst);
            unsafe {
                crate::vst2::ui::open_vst2_gui(
                    effect_ptr,
                    instance_id,
                    &display_name,
                    &self.event_tx,
                    &self.cmd_tx,
                );
            }
        }
    }

    fn add_midi_mapping(&self, mapping: crate::midi::MidiCcMapping) {
        let existing = self
            .midi_mapping_table
            .borrow()
            .get(&mapping.source)
            .cloned();
        if let Some(existing_mapping) = existing {
            if existing_mapping.target == mapping.target {
                return;
            }
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingConflict {
                    source: mapping.source.clone(),
                    existing_label: existing_mapping.label.clone(),
                }));
            return;
        }

        let old_source = self
            .midi_mapping_table
            .borrow()
            .find_by_target(&mapping.target)
            .map(|m| m.source.clone());
        if let Some(old_source) = old_source {
            self.midi_mapping_table.borrow_mut().remove(&old_source);
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingRemoved(old_source)));
        }

        self.midi_mapping_table.borrow_mut().insert(mapping.clone());
        self.rebuild_resolved_mappings();
        let _ = self
            .event_tx
            .send(PwEvent::Plugin(PluginEvent::MidiMappingAdded(mapping)));
    }

    fn remove_midi_mappings_where(
        &self,
        pred: impl Fn(&crate::midi::MidiCcMapping) -> bool,
    ) -> usize {
        let removed: Vec<crate::midi::MidiCcSource> = self
            .midi_mapping_table
            .borrow()
            .all_mappings()
            .into_iter()
            .filter(|m| pred(m))
            .map(|m| m.source.clone())
            .collect();
        if removed.is_empty() {
            return 0;
        }
        {
            let mut table = self.midi_mapping_table.borrow_mut();
            for source in &removed {
                table.remove(source);
            }
        }
        self.rebuild_resolved_mappings();
        let n = removed.len();
        for source in removed {
            let _ = self
                .event_tx
                .send(PwEvent::Plugin(PluginEvent::MidiMappingRemoved(source)));
        }
        n
    }

    fn rebuild_resolved_mappings(&self) {
        let table = self.midi_mapping_table.borrow();

        let mut per_instance: HashMap<u64, Vec<crate::midi::filter::ResolvedMappingEntry>> =
            HashMap::new();

        for mapping in table.all_mappings() {
            let instance_id = mapping.target.instance_id;
            if let Some(entry) = self.resolve_mapping_entry(mapping) {
                per_instance.entry(instance_id).or_default().push(entry);
            }
        }

        let mut resolved_for = |id: &u64| {
            Arc::new(crate::midi::filter::ResolvedMappings::new(
                per_instance.remove(id).unwrap_or_default(),
            ))
        };
        for (id, filter) in self.lv2_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.clap_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.vst3_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.vst2_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        for (id, filter) in self.ladspa_filters.borrow().iter() {
            filter.update_mappings(resolved_for(id));
        }
        drop(table);
        let ids: Vec<u64> = self.remote.borrow().keys().copied().collect();
        for id in ids {
            let mappings = self.remote_mappings(id);
            self.send_remote(id, &PwCommand::ReplaceMidiMappings(mappings));
        }
    }

    fn resolve_mapping_entry(
        &self,
        mapping: &crate::midi::MidiCcMapping,
    ) -> Option<crate::midi::filter::ResolvedMappingEntry> {
        let instance_id = mapping.target.instance_id;
        let port_index = mapping.target.port_index;

        if let Some(inst_rc) = self.lv2_instances.borrow().get(&instance_id) {
            let inst = inst_rc.borrow();
            let cp = inst
                .control_inputs
                .iter()
                .find(|cp| cp.index == port_index)?;
            return Some(crate::midi::filter::ResolvedMappingEntry {
                port_updates: inst.port_updates.clone(),
                port_index,
                instance_id,
                min: cp.min,
                max: cp.max,
                mode: mapping.mode,
                source: mapping.source.clone(),
                is_logarithmic: cp.is_logarithmic && cp.min > 0.0 && cp.max > cp.min,
                is_toggle: cp.is_toggle,
                step_count: cp.step_count,
            });
        }

        if let Some(inst_rc) = self.clap_instances.borrow().get(&instance_id) {
            let inst = inst_rc.borrow();
            let p = inst.params.iter().find(|p| p.port_index == port_index)?;
            return Some(crate::midi::filter::ResolvedMappingEntry {
                port_updates: inst.port_updates.clone(),
                port_index,
                instance_id,
                min: p.min as f32,
                max: p.max as f32,
                mode: mapping.mode,
                source: mapping.source.clone(),
                is_logarithmic: false,
                is_toggle: p.is_toggle,
                step_count: p.step_count,
            });
        }

        if let Some(inst_rc) = self.vst3_instances.borrow().get(&instance_id) {
            let inst = inst_rc.borrow();
            let p = inst.params.iter().find(|p| p.port_index == port_index)?;
            return Some(crate::midi::filter::ResolvedMappingEntry {
                port_updates: inst.port_updates.clone(),
                port_index,
                instance_id,
                min: 0.0,
                max: 1.0,
                mode: mapping.mode,
                source: mapping.source.clone(),
                is_logarithmic: false,
                is_toggle: p.is_toggle,
                step_count: p.step_count,
            });
        }
        if let Some(inst_rc) = self.vst2_instances.borrow().get(&instance_id) {
            let inst = inst_rc.borrow();
            let p = inst.params.iter().find(|p| p.port_index == port_index)?;
            return Some(crate::midi::filter::ResolvedMappingEntry {
                port_updates: inst.port_updates.clone(),
                port_index,
                instance_id,
                min: 0.0,
                max: 1.0,
                mode: mapping.mode,
                source: mapping.source.clone(),
                is_logarithmic: false,
                is_toggle: p.is_toggle,
                step_count: p.step_count,
            });
        }

        if let Some(inst_rc) = self.ladspa_instances.borrow().get(&instance_id) {
            let inst = inst_rc.borrow();
            let p = inst.params.iter().find(|p| p.port_index == port_index)?;
            return Some(crate::midi::filter::ResolvedMappingEntry {
                port_updates: inst.port_updates.clone(),
                port_index,
                instance_id,
                min: p.meta.min,
                max: p.meta.max,
                mode: mapping.mode,
                source: mapping.source.clone(),
                is_logarithmic: p.meta.logarithmic && p.meta.min > 0.0 && p.meta.max > p.meta.min,
                is_toggle: p.meta.toggled,
                step_count: p.meta.steps,
            });
        }

        log::debug!(
            "MIDI mapping target instance {} not loaded yet",
            instance_id
        );
        None
    }
}

pub(crate) fn owned_node_tags(
    node_name: &str,
    media_class: &str,
) -> (Option<SubgraphTag>, Option<String>) {
    if let Some(rest) = node_name.strip_prefix("zestbay.subgraph.") {
        let (id, suffix) = rest.split_once('.').unwrap_or((rest, ""));
        let device = media_class == "Audio/Sink" || media_class == "Audio/Source";
        let (role, side) = match suffix {
            "in" => (
                SubgraphRole::In,
                if device {
                    SubgraphSide::External
                } else {
                    SubgraphSide::Both
                },
            ),
            "in.int" => (SubgraphRole::In, SubgraphSide::Internal),
            "out" => (
                SubgraphRole::Out,
                if device {
                    SubgraphSide::External
                } else {
                    SubgraphSide::Both
                },
            ),
            "out.int" => (SubgraphRole::Out, SubgraphSide::Internal),
            _ => return (None, None),
        };
        if id.is_empty() {
            return (None, None);
        }
        return (
            Some(SubgraphTag {
                id: id.to_string(),
                role,
                side,
            }),
            None,
        );
    }
    if let Some(rest) = node_name.strip_prefix("zestbay.vdev.") {
        let id = rest.split('.').next().unwrap_or("");
        if !id.is_empty() {
            return (None, Some(id.to_string()));
        }
    }
    (None, None)
}

fn parse_node(global: &GlobalObject<&DictRef>) -> Option<Node> {
    let props = global.props.as_ref()?;

    let name = props.get("node.name").unwrap_or_default().to_string();
    let description = props
        .get("node.description")
        .or_else(|| props.get("node.nick"))
        .unwrap_or_default()
        .to_string();
    let media_class = props.get("media.class").unwrap_or_default().to_string();

    let effective_class = if !media_class.is_empty() {
        media_class.clone()
    } else {
        let mt = props.get("media.type").unwrap_or_default();
        let mc = props.get("media.category").unwrap_or_default();
        if !mt.is_empty() || !mc.is_empty() {
            format!("{}/{}", mt, mc)
        } else {
            String::new()
        }
    };

    let media_type = if effective_class.contains("Audio") {
        Some(MediaType::Audio)
    } else if effective_class.contains("Video") {
        Some(MediaType::Video)
    } else if effective_class.contains("Midi") {
        Some(MediaType::Midi)
    } else {
        None
    };

    let is_plugin = props.get("zestbay.plugin.instance_id").is_some();

    let node_type = if is_plugin {
        Some(NodeType::Plugin)
    } else if effective_class.contains("Sink") {
        Some(NodeType::Sink)
    } else if effective_class.contains("Source") && !effective_class.contains("Stream") {
        Some(NodeType::Source)
    } else if effective_class.contains("Stream/Output") || effective_class.contains("Playback") {
        Some(NodeType::StreamOutput)
    } else if effective_class.contains("Stream/Input") || effective_class.contains("Record") {
        Some(NodeType::StreamInput)
    } else if effective_class.contains("Duplex") || effective_class.contains("Bridge") {
        Some(NodeType::Duplex)
    } else {
        None
    };

    let is_jack = props
        .get("client.api")
        .map(|v| v == "jack")
        .unwrap_or(false);
    let is_bridge = effective_class.contains("Bridge");
    let is_virtual = props
        .get("node.virtual")
        .map(|v| v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        || (matches!(node_type, Some(NodeType::Sink) | Some(NodeType::Source))
            && props.get("device.id").is_none()
            && !is_jack
            && !is_bridge);

    let (subgraph, vdev_id) = owned_node_tags(&name, &media_class);
    let node_type = match &subgraph {
        Some(tag) if tag.side == SubgraphSide::Both => Some(NodeType::Duplex),
        _ => node_type,
    };

    Some(Node {
        id: global.id,
        name,
        description,
        media_type,
        node_type,
        is_virtual,
        is_jack,
        is_bridge,
        ready: true,
        subgraph,
        vdev_id,
        link_group: props
            .get("node.link-group")
            .filter(|g| !g.is_empty())
            .map(str::to_string),
        media_name: String::new(),
        volume: None,
        hw_volume: None,
        device_id: props.get("device.id").and_then(|d| d.parse().ok()),
    })
}

fn port_media_type(
    format_dsp: Option<&str>,
    name: &str,
    node_media_type: impl FnOnce() -> Option<MediaType>,
) -> Option<MediaType> {
    match format_dsp.map(|s| s.to_ascii_lowercase()) {
        Some(dsp) if dsp.contains("midi") || dsp.contains("ump") => Some(MediaType::Midi),
        Some(dsp) if dsp.contains("audio") => Some(MediaType::Audio),
        _ if name.starts_with("midi_") => Some(MediaType::Midi),
        _ => node_media_type(),
    }
}

fn parse_port(global: &GlobalObject<&DictRef>, graph: &Arc<GraphState>) -> Option<Port> {
    let props = global.props.as_ref()?;

    let node_id: ObjectId = match props.get("node.id") {
        Some(v) => match v.parse() {
            Ok(id) => id,
            Err(_) => {
                log::debug!("Port {}: failed to parse node.id {:?}", global.id, v);
                return None;
            }
        },
        None => {
            log::debug!("Port {}: missing node.id property", global.id);
            return None;
        }
    };
    let name = props.get("port.name").unwrap_or_default().to_string();
    let channel = props.get("audio.channel").map(String::from);
    let physical_index = props.get("port.physical").and_then(|s| s.parse().ok());

    let direction = match props.get("port.direction") {
        Some("in") => PortDirection::Input,
        Some("out") => PortDirection::Output,
        Some(other) => {
            log::debug!(
                "Port {} (node {}): unknown port.direction {:?}",
                global.id,
                node_id,
                other
            );
            return None;
        }
        None => {
            if name.starts_with("input") || name.starts_with("playback") {
                log::debug!(
                    "Port {} (node {}): missing port.direction, inferred Input from name {:?}",
                    global.id,
                    node_id,
                    name
                );
                PortDirection::Input
            } else if name.starts_with("output")
                || name.starts_with("capture")
                || name.starts_with("monitor")
            {
                log::debug!(
                    "Port {} (node {}): missing port.direction, inferred Output from name {:?}",
                    global.id,
                    node_id,
                    name
                );
                PortDirection::Output
            } else {
                log::warn!(
                    "Port {} (node {}): missing port.direction, cannot infer from name {:?}. Props: {:?}",
                    global.id,
                    node_id,
                    name,
                    props_to_debug(props)
                );
                return None;
            }
        }
    };

    let media_type = port_media_type(props.get("format.dsp"), &name, || {
        graph.get_node(node_id).and_then(|n| n.media_type)
    });
    let port_group = props.get("port.group").map(String::from);
    let port_alias = props.get("port.alias").map(String::from);

    Some(Port {
        id: global.id,
        node_id,
        name,
        direction,
        media_type,
        channel,
        physical_index,
        port_group,
        port_alias,
    })
}

fn props_to_debug(props: &DictRef) -> Vec<(String, String)> {
    props
        .iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect()
}

fn parse_link_from_props(global: &GlobalObject<&DictRef>) -> Option<Link> {
    let props = global.props.as_ref()?;

    Some(Link {
        id: global.id,
        output_node_id: props.get("link.output.node")?.parse().ok()?,
        output_port_id: props.get("link.output.port")?.parse().ok()?,
        input_node_id: props.get("link.input.node")?.parse().ok()?,
        input_port_id: props.get("link.input.port")?.parse().ok()?,
        active: false,
    })
}

fn build_plugin_info(
    world: &lilv::World,
    plugin: &lilv::plugin::Plugin,
) -> Option<crate::lv2::Lv2PluginInfo> {
    let uri = plugin.uri().as_uri()?.to_string();
    let name = plugin.name().as_str()?.to_string();
    let category = crate::lv2::Lv2PluginCategory::from_class_label(
        plugin.class().label().as_str().unwrap_or("Plugin"),
    );
    let author = plugin
        .author_name()
        .and_then(|n| n.as_str().map(String::from));

    let classification = crate::lv2::scanner::classify_lv2_ports(world, plugin)?;

    let required_features: Vec<String> = plugin
        .required_features()
        .iter()
        .filter_map(|n| n.as_uri().map(String::from))
        .collect();

    Some(crate::lv2::Lv2PluginInfo {
        uri,
        name,
        category,
        author,
        ports: classification.ports,
        audio_inputs: classification.audio_inputs,
        audio_outputs: classification.audio_outputs,
        control_inputs: classification.control_inputs,
        control_outputs: classification.control_outputs,
        required_features,
        compatible: true,
        has_ui: false,
        format: crate::lv2::PluginFormat::Lv2,
        library_path: String::new(),
        ladspa_ids: Vec::new(),
    })
}

fn slot_values(updates: &crate::plugin::types::PortUpdates) -> Vec<(usize, f32)> {
    updates
        .control_inputs
        .iter()
        .map(|s| (s.port_index, s.value.load()))
        .collect()
}

fn slot_value(updates: &crate::plugin::types::PortUpdates, port_index: usize) -> Option<f32> {
    updates
        .control_inputs
        .iter()
        .find(|s| s.port_index == port_index)
        .map(|s| s.value.load())
}

fn upsert_param(params: &mut Vec<(usize, f32)>, port_index: usize, value: f32) {
    match params.iter_mut().find(|(p, _)| *p == port_index) {
        Some(entry) => entry.1 = value,
        None => params.push((port_index, value)),
    }
}

fn diff_params(reported: &mut Vec<(usize, f32)>, current: &[(usize, f32)]) -> Vec<(usize, f32)> {
    let same_ports =
        reported.len() == current.len() && reported.iter().zip(current).all(|(a, b)| a.0 == b.0);
    if !same_ports {
        *reported = current.to_vec();
        return Vec::new();
    }
    let mut changed = Vec::new();
    for (prev, &(port_index, value)) in reported.iter_mut().zip(current) {
        if prev.1.to_bits() != value.to_bits() {
            prev.1 = value;
            changed.push((port_index, value));
        }
    }
    changed
}

fn is_allowed_same_node_link(output: &Port, input: &Port) -> bool {
    matches!(
        (&output.port_group, &input.port_group),
        (Some(a), Some(b)) if a != b
    )
}

fn create_link(
    graph: &Arc<GraphState>,
    core: &CoreRc,
    output_port_id: ObjectId,
    input_port_id: ObjectId,
) {
    let output_port = match graph.get_port(output_port_id) {
        Some(p) if p.direction == PortDirection::Output => p,
        _ => {
            log::warn!("Invalid output port {}", output_port_id);
            return;
        }
    };

    let input_port = match graph.get_port(input_port_id) {
        Some(p) if p.direction == PortDirection::Input => p,
        _ => {
            log::warn!("Invalid input port {}", input_port_id);
            return;
        }
    };

    if output_port.node_id == input_port.node_id
        && !is_allowed_same_node_link(&output_port, &input_port)
    {
        log::warn!(
            "Rejected self-loop: port {} and port {} belong to the same node {}",
            output_port_id,
            input_port_id,
            output_port.node_id
        );
        return;
    }

    if let (Some(out_mt), Some(in_mt)) = (output_port.media_type, input_port.media_type)
        && out_mt != in_mt
    {
        log::warn!(
            "Rejected media type mismatch: port {} ({:?}, {:?}) -> port {} ({:?}, {:?})",
            output_port_id,
            output_port.name,
            out_mt,
            input_port_id,
            input_port.name,
            in_mt,
        );
        return;
    }

    log::debug!(
        "Creating link: port {} ({:?}, {:?}) -> port {} ({:?}, {:?})",
        output_port_id,
        output_port.name,
        output_port.media_type,
        input_port_id,
        input_port.name,
        input_port.media_type,
    );

    let props = pipewire::properties::properties! {
        *pipewire::keys::LINK_OUTPUT_NODE => output_port.node_id.to_string(),
        *pipewire::keys::LINK_OUTPUT_PORT => output_port_id.to_string(),
        *pipewire::keys::LINK_INPUT_NODE => input_port.node_id.to_string(),
        *pipewire::keys::LINK_INPUT_PORT => input_port_id.to_string(),
        *pipewire::keys::OBJECT_LINGER => "true",
    };

    if let Err(e) = core.create_object::<PwLink>("link-factory", &props) {
        log::error!("Failed to create link: {}", e);
    }
}

#[cfg(test)]
mod owned_tag_tests {
    use super::*;

    #[test]
    fn owned_tags_from_node_names() {
        let (t, v) = owned_node_tags("zestbay.subgraph.sg-1a.in", "");
        assert_eq!(
            t,
            Some(SubgraphTag {
                id: "sg-1a".into(),
                role: SubgraphRole::In,
                side: SubgraphSide::Both
            })
        );
        assert!(v.is_none());
        let (t, _) = owned_node_tags("zestbay.subgraph.sg-1a.in", "Audio/Sink");
        assert_eq!(t.unwrap().side, SubgraphSide::External);
        let (t, _) = owned_node_tags("zestbay.subgraph.sg-1a.out.int", "Stream/Input/Audio");
        let t = t.unwrap();
        assert_eq!(
            (t.role, t.side),
            (SubgraphRole::Out, SubgraphSide::Internal)
        );
        assert_eq!(
            owned_node_tags("zestbay.vdev.vd-9.out", "Stream/Output/Audio")
                .1
                .as_deref(),
            Some("vd-9")
        );
        assert_eq!(
            owned_node_tags("zestbay.vdev.vd-9", "Audio/Sink")
                .1
                .as_deref(),
            Some("vd-9")
        );
        assert_eq!(
            owned_node_tags("alsa_output.pci", "Audio/Sink"),
            (None, None)
        );
        assert_eq!(
            owned_node_tags("zestbay.subgraph.sg-1.weird", ""),
            (None, None)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn port(group: Option<&str>) -> Port {
        Port {
            id: 1,
            node_id: 1,
            name: "p".into(),
            direction: PortDirection::Output,
            media_type: Some(MediaType::Midi),
            channel: None,
            physical_index: None,
            port_group: group.map(String::from),
            port_alias: None,
        }
    }

    #[test]
    fn remote_plugin_stops_after_second_death_in_window() {
        let t0 = Instant::now();
        let mut deaths = Vec::new();
        assert!(remote_death_allows_restart(&mut deaths, t0));
        assert!(!remote_death_allows_restart(&mut deaths, t0 + Duration::from_secs(10)));
        let mut spaced = Vec::new();
        assert!(remote_death_allows_restart(&mut spaced, t0));
        assert!(remote_death_allows_restart(&mut spaced, t0 + Duration::from_secs(31)));
    }

    #[test]
    fn repeated_pipewire_loss_stops_being_transient() {
        let t0 = Instant::now();
        let mut lost = Vec::new();
        for i in 0..MAX_REMOTE_LOST as u64 {
            assert!(remote_lost_is_transient(&mut lost, t0 + Duration::from_secs(i)));
        }
        assert!(!remote_lost_is_transient(&mut lost, t0 + Duration::from_secs(5)));
    }

    #[test]
    fn restart_loop_guard_gives_up_on_rapid_repeats() {
        let t0 = Instant::now();
        let mut g = RestartLoopGuard::default();
        assert!(g.allow(t0));
        assert!(g.allow(t0 + Duration::from_secs(3)));
        assert!(g.allow(t0 + Duration::from_secs(6)));
        assert!(!g.allow(t0 + Duration::from_secs(9)));
    }

    #[test]
    fn restart_loop_guard_resets_after_a_quiet_window() {
        let t0 = Instant::now();
        let mut g = RestartLoopGuard::default();
        assert!(g.allow(t0));
        assert!(g.allow(t0 + Duration::from_secs(5)));
        assert!(g.allow(t0 + Duration::from_secs(9)));
        let later = t0 + Duration::from_secs(9) + RESTART_LOOP_WINDOW;
        assert!(g.allow(later));
        assert!(g.allow(later + Duration::from_secs(1)));
        assert!(g.allow(later + Duration::from_secs(2)));
        assert!(!g.allow(later + Duration::from_secs(3)));
    }

    #[test]
    fn diff_params_reports_only_changes() {
        let mut reported = vec![(0, 0.5), (1, 1.0)];
        assert!(diff_params(&mut reported, &[(0, 0.5), (1, 1.0)]).is_empty());
        assert_eq!(
            diff_params(&mut reported, &[(0, 0.25), (1, 1.0)]),
            vec![(0, 0.25)]
        );
        assert_eq!(reported, vec![(0, 0.25), (1, 1.0)]);
        assert!(diff_params(&mut reported, &[(0, 0.25), (1, 1.0)]).is_empty());
    }

    #[test]
    fn diff_params_resets_when_ports_change() {
        let mut reported = vec![(0, 0.5)];
        assert!(diff_params(&mut reported, &[(0, 0.1), (1, 0.2)]).is_empty());
        assert_eq!(reported, vec![(0, 0.1), (1, 0.2)]);
    }

    #[test]
    fn upsert_param_replaces_or_appends() {
        let mut params = vec![(3, 1.0)];
        upsert_param(&mut params, 3, 2.0);
        upsert_param(&mut params, 5, 0.5);
        assert_eq!(params, vec![(3, 2.0), (5, 0.5)]);
    }

    #[test]
    fn same_node_links_need_distinct_port_groups() {
        assert!(!is_allowed_same_node_link(&port(None), &port(None)));
        assert!(!is_allowed_same_node_link(
            &port(Some("a")),
            &port(Some("a"))
        ));
        assert!(!is_allowed_same_node_link(&port(Some("a")), &port(None)));
        assert!(is_allowed_same_node_link(
            &port(Some("a")),
            &port(Some("b"))
        ));
    }

    #[test]
    fn port_media_type_detection() {
        let none = || None;
        let audio = || Some(MediaType::Audio);
        assert_eq!(
            port_media_type(Some("8 bit raw midi"), "x", audio),
            Some(MediaType::Midi)
        );
        assert_eq!(
            port_media_type(Some("32 bit raw UMP"), "x", audio),
            Some(MediaType::Midi)
        );
        assert_eq!(
            port_media_type(Some("32 bit float mono audio"), "midi_in", none),
            Some(MediaType::Audio)
        );
        assert_eq!(
            port_media_type(None, "midi_in", audio),
            Some(MediaType::Midi)
        );
        assert_eq!(
            port_media_type(None, "in_FL", audio),
            Some(MediaType::Audio)
        );
        assert_eq!(port_media_type(None, "in_FL", none), None);
    }
}
