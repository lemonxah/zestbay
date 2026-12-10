use super::*;

pub(super) enum GtkCommand {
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

pub(super) static GTK_CMD_TX: OnceLock<Mutex<Sender<GtkCommand>>> = OnceLock::new();
static GTK_THREAD_ID: OnceLock<std::thread::ThreadId> = OnceLock::new();

static OPEN_UI_SET: OnceArcMutex<std::collections::HashSet<u64>> = OnceLock::new();

static CLOSING_FLAGS: OnceArcMutex<HashMap<u64, Arc<AtomicBool>>> = OnceLock::new();

pub(super) fn closing_flags() -> &'static Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>> {
    CLOSING_FLAGS.get_or_init(|| Arc::new(Mutex::new(HashMap::new())))
}

pub(super) fn open_ui_set() -> &'static Arc<Mutex<std::collections::HashSet<u64>>> {
    OPEN_UI_SET.get_or_init(|| Arc::new(Mutex::new(std::collections::HashSet::new())))
}

pub(super) fn ensure_gtk_thread() -> &'static Mutex<Sender<GtkCommand>> {
    GTK_CMD_TX.get_or_init(|| {
        let (tx, rx) = std::sync::mpsc::channel::<GtkCommand>();

        std::thread::Builder::new()
            .name("zestbay-gtk".into())
            .spawn(move || {
                gtk_thread_main(rx);
            })
            .expect("Failed to spawn GTK thread");

        Mutex::new(tx)
    })
}

pub(super) fn send_gtk_command(cmd: GtkCommand) -> bool {
    match GTK_CMD_TX.get() {
        Some(tx) => match tx.lock() {
            Ok(tx) => tx.send(cmd).is_ok(),
            Err(_) => false,
        },
        None => false,
    }
}

pub(super) fn on_gtk_thread() -> bool {
    GTK_THREAD_ID
        .get()
        .is_some_and(|id| *id == std::thread::current().id())
}

pub(super) enum WindowKind {
    Suil {
        gtk_window: *mut c_void,
        suil_instance: *mut c_void,
        suil_host: *mut c_void,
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
    pub(super) timer_data: *mut UiTimerData,
    pub(super) timer_source_id: c_uint,
    pub(super) _features: Box<UiHostFeatures>,
}

pub(super) struct GtkThreadState {
    cmd_rx: std::sync::mpsc::Receiver<GtkCommand>,
    pub(super) windows: HashMap<u64, WindowState>,
    pub(super) event_tx_cache: Option<Sender<PwEvent>>,
}

unsafe extern "C" fn gtk_poll_commands(data: *mut c_void) -> c_int {
    if data.is_null() {
        return 0;
    }
    let state = unsafe { &mut *(data as *mut GtkThreadState) };

    while let Ok(cmd) = state.cmd_rx.try_recv() {
        match cmd {
            GtkCommand::Open(req) => {
                if state.event_tx_cache.is_none() {
                    state.event_tx_cache = Some(req.event_tx.clone());
                }
                handle_open_window(state, req);
            }
            GtkCommand::Close {
                instance_id,
                destroyed_by_gtk,
                ack,
            } => {
                handle_close_window(state, instance_id, destroyed_by_gtk);
                if let Some(ack) = ack {
                    let _ = ack.send(());
                }
            }
            GtkCommand::Shutdown => {
                let ids: Vec<u64> = state.windows.keys().copied().collect();
                for id in ids {
                    handle_close_window(state, id, false);
                }
                unsafe {
                    gtk_main_quit();
                }
                return 0;
            }
        }
    }

    1
}

fn gtk_thread_main(cmd_rx: std::sync::mpsc::Receiver<GtkCommand>) {
    let _ = GTK_THREAD_ID.set(std::thread::current().id());
    unsafe {
        gtk_init(ptr::null_mut(), ptr::null_mut());
    }

    let state = Box::into_raw(Box::new(GtkThreadState {
        cmd_rx,
        windows: HashMap::new(),
        event_tx_cache: None,
    }));

    unsafe {
        g_timeout_add(16, Some(gtk_poll_commands), state as *mut c_void);
    }

    log::info!("Persistent GTK thread started — running gtk_main()");
    unsafe {
        gtk_main();
    }
    log::info!("Persistent GTK thread exiting");

    let _ = unsafe { Box::from_raw(state) };
}
