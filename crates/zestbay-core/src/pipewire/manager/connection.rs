use super::*;

type CoreErrorListener = crate::pipewire::listen::Listener<
    pipewire::sys::pw_core_events,
    Box<dyn Fn(u32, i32, i32, &str)>,
>;
type RegistryListener = crate::pipewire::listen::Listener<
    pipewire::sys::pw_registry_events,
    crate::pipewire::listen::RegistryFns,
>;

pub(super) fn reconnect_loop(
    graph: Arc<GraphState>,
    event_tx: Sender<PwEvent>,
    cmd_tx_for_pw: Sender<PwCommand>,
    router: Arc<Mutex<Router>>,
    tick: u64,
    cooldown: u64,
    isolated: bool,
) {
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
        lock(&router).disconnect(&event_tx);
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

    let host = Rc::new(Host::new(
        HostInit {
            graph,
            context: &context,
            core: &core,
            registry: &registry,
            event_tx,
            cmd_tx,
            urid_mapper,
            remote_tx,
            isolated,
            tick_interval_ms,
            operation_cooldown_ms,
        },
        carry,
    ));

    let lost: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    let _core_listener = watch_clock_defaults(&core, &host);
    let _core_errors = watch_connection_loss(&core, &mainloop, &lost, router, event_tx);
    let _registry_listener = watch_registry(&registry, &host);
    let _remote_receiver = remote_rx.attach(mainloop.loop_(), {
        let host = host.clone();
        move |msg| host.on_remote_msg(msg)
    });

    let (wake_tx, wake_rx) = pipewire::channel::channel::<()>();
    let _cmd_receiver = receive_commands(wake_rx, mainloop.loop_(), &host, router);

    host.restore_carryover(carry);
    lock(router).connect(wake_tx.clone());
    let _ = wake_tx.send(());

    let timer = mainloop.loop_().add_timer({
        let host = host.clone();
        move |_| host.tick()
    });
    let _ = timer.update_timer(
        Some(Duration::from_millis(tick_interval_ms)),
        Some(Duration::from_millis(tick_interval_ms)),
    );

    log::info!("PipeWire thread connected");
    let _ = event_tx.send(PwEvent::Connected);
    mainloop.run();

    let _ = timer.update_timer(None, None);
    host.save_carryover(carry);

    Err(lost
        .borrow_mut()
        .take()
        .unwrap_or_else(|| "PipeWire main loop stopped".to_string()))
}

fn watch_clock_defaults(core: &CoreRc, host: &Rc<Host>) -> pipewire::core::Listener {
    let host = host.clone();
    core.add_listener_local()
        .info(move |info| {
            if let Some(props) = info.props() {
                if let Some(rate) = props
                    .prop("default.clock.rate")
                    .and_then(|s| s.parse::<u32>().ok())
                    && host.default_rate.replace(rate) != rate
                {
                    log::info!("PipeWire default sample rate: {} Hz", rate);
                }
                if let Some(q) = props
                    .prop("default.clock.quantum")
                    .and_then(|s| s.parse::<u32>().ok())
                    && host.quantum.replace(q) != q
                {
                    log::info!("PipeWire default quantum: {} frames", q);
                }
            }
        })
        .register()
}

fn watch_connection_loss(
    core: &CoreRc,
    mainloop: &MainLoopRc,
    lost: &Rc<RefCell<Option<String>>>,
    router: &Arc<Mutex<Router>>,
    event_tx: &Sender<PwEvent>,
) -> CoreErrorListener {
    let mainloop = mainloop.clone();
    let lost = lost.clone();
    let router = router.clone();
    let event_tx = event_tx.clone();
    crate::pipewire::listen::on_core_error(core, move |id, seq, res, message| {
        if id == pipewire::core::PW_ID_CORE && res == -libc::EPIPE {
            log::error!("PipeWire connection lost: {}", message);
            lock(&router).disconnect(&event_tx);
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
}

fn watch_registry(registry: &RegistryRc, host: &Rc<Host>) -> RegistryListener {
    let host_g = host.clone();
    let host_r = host.clone();
    crate::pipewire::listen::on_registry(
        registry,
        move |global| host_g.on_global(global),
        move |id| host_r.on_global_remove(id),
    )
}

fn receive_commands<'l>(
    wake_rx: pipewire::channel::Receiver<()>,
    loop_: &'l pipewire::loop_::Loop,
    host: &Rc<Host>,
    router: &Arc<Mutex<Router>>,
) -> pipewire::channel::AttachedReceiver<'l, ()> {
    wake_rx.attach(loop_, {
        let host = host.clone();
        let router = router.clone();
        move |()| {
            let waiting = lock(&router).take_waiting();
            for cmd in waiting {
                host.handle_command(cmd);
            }
        }
    })
}
