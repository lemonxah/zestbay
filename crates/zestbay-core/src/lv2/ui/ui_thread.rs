use super::*;

use std::time::Instant;

const LOOP_WAIT: Duration = Duration::from_millis(8);
const TICK_INTERVAL: Duration = Duration::from_millis(33);

pub(super) enum UiCommand {
    Open(OpenUiRequest),
    Close {
        instance_id: u64,
        destroyed_by_gtk: bool,
        ack: Option<std::sync::mpsc::Sender<()>>,
    },
    Shutdown,
}

pub(super) struct OpenUiRequest {
    pub(super) plugin_uri: String,
    pub(super) instance_id: u64,
    pub(super) cmd_tx: Sender<PwCommand>,
    pub(super) event_tx: Sender<PwEvent>,
    pub(super) control_values: Vec<(usize, f32)>,
    pub(super) port_updates: crate::lv2::types::SharedPortUpdates,
    pub(super) urid_mapper: Arc<UridMapper>,
    pub(super) lv2_handle: *mut c_void,
    pub(super) extension_data_fn: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
    pub(super) sample_rate: f32,
}

unsafe impl Send for OpenUiRequest {}
type OnceArcMutex<A> = OnceLock<Arc<Mutex<A>>>;

pub(super) static UI_CMD_TX: OnceLock<Mutex<Sender<UiCommand>>> = OnceLock::new();
static UI_THREAD_ID: OnceLock<std::thread::ThreadId> = OnceLock::new();

static OPEN_UI_SET: OnceArcMutex<std::collections::HashSet<u64>> = OnceLock::new();

static CLOSING_FLAGS: OnceArcMutex<HashMap<u64, Arc<AtomicBool>>> = OnceLock::new();

pub(super) fn closing_flags() -> &'static Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>> {
    CLOSING_FLAGS.get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
}

pub(super) fn open_ui_set() -> &'static Arc<Mutex<std::collections::HashSet<u64>>> {
    OPEN_UI_SET.get_or_init(|| Arc::new(Mutex::new(std::collections::HashSet::new())))
}

pub(super) fn ensure_ui_thread() -> &'static Mutex<Sender<UiCommand>> {
    UI_CMD_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<UiCommand>();

        std::thread::Builder::new()
            .name("zestbay-plugin-ui".into())
            .spawn(move || {
                ui_thread_main(rx);
            })
            .expect("Failed to spawn the plugin UI thread");

        Mutex::new(tx)
    })
}

pub(super) fn send_ui_command(cmd: UiCommand) -> bool {
    match UI_CMD_TX.get() {
        Some(tx) => match tx.lock() {
            Ok(tx) => tx.send(cmd).is_ok(),
            Err(_) => false,
        },
        None => false,
    }
}

pub(super) fn on_ui_thread() -> bool {
    UI_THREAD_ID
        .get()
        .is_some_and(|id| *id == std::thread::current().id())
}

pub(super) enum WindowKind {
    Gtk {
        window: *mut c_void,
        descriptor: *const Lv2UiDescriptor,
        handle: *mut c_void,
    },
    X11 {
        embed: Box<zestbay_ui_toolkit::EmbedWindow>,
        descriptor: *const Lv2UiDescriptor,
        handle: *mut c_void,
    },
    External {
        descriptor: *const Lv2UiDescriptor,
        handle: *mut c_void,
        widget: *mut ExternalUiWidget,
    },
}

pub(super) struct WindowState {
    pub(super) kind: WindowKind,
    pub(super) controller_ptr: *mut c_void,
    pub(super) timer: UiTimer,
    pub(super) _features: Box<UiHostFeatures>,
}

pub(super) struct UiThreadState {
    pub(super) windows: HashMap<u64, WindowState>,
    pub(super) event_tx_cache: Option<Sender<PwEvent>>,
}

fn handle_command(state: &mut UiThreadState, cmd: UiCommand) -> bool {
    match cmd {
        UiCommand::Open(req) => {
            if state.event_tx_cache.is_none() {
                state.event_tx_cache = Some(req.event_tx.clone());
            }
            handle_open_window(state, req);
        }
        UiCommand::Close {
            instance_id,
            destroyed_by_gtk,
            ack,
        } => {
            handle_close_window(state, instance_id, destroyed_by_gtk);
            if let Some(ack) = ack {
                let _ = ack.send(());
            }
        }
        UiCommand::Shutdown => return false,
    }
    true
}

fn pump_windows(state: &mut UiThreadState) {
    if let Some(gtk) = zestbay_ui_toolkit::loaded_gtk3() {
        gtk.pump();
    }

    let closed: Vec<u64> = state
        .windows
        .iter()
        .filter(|(_, ws)| matches!(&ws.kind, WindowKind::X11 { embed, .. } if embed.pump()))
        .map(|(&id, _)| id)
        .collect();
    for instance_id in closed {
        handle_close_window(state, instance_id, false);
    }
}

fn tick_windows(state: &mut UiThreadState) {
    let finished: Vec<u64> = state
        .windows
        .iter_mut()
        .filter_map(|(&id, ws)| (!ws.timer.tick()).then_some(id))
        .collect();
    for instance_id in finished {
        handle_close_window(state, instance_id, false);
    }
}

fn ui_thread_main(cmd_rx: std::sync::mpsc::Receiver<UiCommand>) {
    let _ = UI_THREAD_ID.set(std::thread::current().id());

    let mut state = UiThreadState {
        windows: HashMap::new(),
        event_tx_cache: None,
    };
    let mut next_tick = Instant::now();

    log::info!("Plugin UI thread started");
    'run: loop {
        let first = match cmd_rx.recv_timeout(LOOP_WAIT) {
            Ok(cmd) => Some(cmd),
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
        };
        for cmd in first.into_iter().chain(std::iter::from_fn(|| cmd_rx.try_recv().ok())) {
            if !handle_command(&mut state, cmd) {
                break 'run;
            }
        }

        pump_windows(&mut state);

        let now = Instant::now();
        if now >= next_tick {
            tick_windows(&mut state);
            next_tick = now + TICK_INTERVAL;
        }
    }

    let ids: Vec<u64> = state.windows.keys().copied().collect();
    for id in ids {
        handle_close_window(&mut state, id, false);
    }
    if let Some(gtk) = zestbay_ui_toolkit::loaded_gtk3() {
        gtk.pump();
    }
    log::info!("Plugin UI thread exiting");
}
