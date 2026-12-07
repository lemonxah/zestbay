mod cli;
mod color_scheme;
mod control;
mod restart;
mod shortcuts;
mod layout;
mod nsm;
mod osc;
mod osd;
mod patchbay;
mod presets;
mod subgraph;
mod theme_css;
mod tray;
mod ui;
mod volume;

use zestbay_core::{exit_now, ladspa, lv2, midi, pipewire, plugin, session, vst3};

use cxx_qt::casting::Upcast;
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQmlEngine, QString, QUrl};
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, Ordering};

pub static SAFE_MODE: AtomicBool = AtomicBool::new(false);

pub static PLUGINS_FROZEN: AtomicBool = AtomicBool::new(false);

#[link(name = "X11")]
unsafe extern "C" {
    fn XInitThreads() -> std::os::raw::c_int;
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).is_some_and(|arg| arg == "--scan-plugin") {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
        plugin::sandbox::run_scan_main(&args[2..]);
    }
    if unsafe { XInitThreads() } == 0 {
        eprintln!("XInitThreads failed; X11 plugin UIs may be unstable");
    }
    unsafe { std::env::set_var("GDK_BACKEND", "x11") };
    if args.get(1).is_some_and(|arg| arg == "--host-plugin") {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
        plugin::host_process::run_host_main(&args[2..]);
    }

    restart::remember_args();
    restart::wait_for_previous();

    let cli = <cli::Cli as clap::Parser>::parse();
    if let Some(shell) = cli.completions {
        cli::print_completions(shell);
        exit_now(0);
    }

    let log_filter = cli.log_filter();
    if let Some(filter) = &log_filter {
        unsafe { std::env::set_var("RUST_LOG", filter) };
    }
    unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Basic") };

    match &log_filter {
        Some(filter) => env_logger::Builder::new().parse_filters(filter).init(),
        None => {
            env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
                .init()
        }
    }

    if let Some(dir) = &cli.config_dir {
        session::set_root_dir(dir.clone());
    }
    if cli.no_save {
        session::set_read_only(true);
    }
    plugin::paths::set_overrides(cli.plugin_path_overrides(), cli.no_standard_plugin_paths);

    if cli.list_sessions {
        cli::print_sessions();
        exit_now(0);
    }
    if cli.list_plugin_paths {
        plugin::paths::set_config(cli::load_saved_plugin_paths());
        cli::print_plugin_paths();
        exit_now(0);
    }

    let managed = match nsm::start() {
        Ok(found) => found,
        Err(e) => {
            log::error!("{e}");
            eprintln!("zestbay: {e}");
            None
        }
    };

    if managed.is_none() {
        let control_socket = zestbay_ctl::socket_path(Some(&session::root_dir()));
        if zestbay_ctl::is_running(&control_socket) {
            cli::hand_over(&cli, &control_socket);
        }
    }

    color_scheme::start();

    let choice = match managed {
        Some(nsm) => {
            if cli.session.is_some() || cli.session_path.is_some() {
                log::warn!("Started by a session manager: ignoring --session and --session-path");
            }
            session::Choice::Path(nsm.path.clone())
        }
        None => cli.session_choice(),
    };
    if let Err(e) = session::init(choice) {
        if let Some(nsm) = managed {
            nsm.error("/nsm/client/open", nsm::ERR_CREATE_FAILED, &e);
        }
        eprintln!("zestbay: {e}");
        exit_now(2);
    }
    if let Some(nsm) = managed {
        nsm.reply("/nsm/client/open", &format!("ZestBay opened {}", nsm.path.display()));
    }
    session::adopt_stray_plugin_state();

    if cli.no_save {
        log::warn!("--no-save: changes made during this run will not be saved");
    }
    if cli.safe_mode {
        log::warn!("Safe mode enabled via --safe-mode flag: skipping plugin restoration");
        SAFE_MODE.store(true, Ordering::SeqCst);
    }
    if cli.no_rules {
        log::warn!("--no-rules: patchbay rules are off for this run");
    }
    let mut options = cli.options();
    if let Some(nsm) = managed {
        let visible = nsm::gui_visible(&session::dir());
        options.start_hidden = Some(!visible);
        nsm.report_gui(visible);
    }
    cli::set_options(options);

    log::info!("Starting ZestBay");

    let mut app = QGuiApplication::new();

    QGuiApplication::set_desktop_file_name(&QString::from("zestbay"));

    let mut engine = QQmlApplicationEngine::new();

    if let Some(engine) = engine.as_mut() {
        engine
            .on_object_created(|_, obj, url| {
                if obj.is_null() {
                    log::error!("QML object creation FAILED for: {:?}", url.to_string());
                } else {
                    log::info!("QML object created successfully for: {:?}", url.to_string());
                }
            })
            .release();
    }

    if let Some(engine) = engine.as_mut() {
        engine
            .on_object_creation_failed(|_, url| {
                log::error!("QML creation failed signal for: {:?}", url.to_string());
            })
            .release();
    }

    let url = QUrl::from("qrc:/qt/qml/ZestBay/qml/main.qml");
    log::info!("Loading QML from: {:?}", url.to_string());
    if let Some(engine) = engine.as_mut() {
        engine.load(&url);
    }

    if let Some(engine) = engine.as_mut() {
        let engine: Pin<&mut QQmlEngine> = engine.upcast_pin();
        engine
            .on_quit(|_| {
                log::info!("QML engine quit signal received");
            })
            .release();
    }

    log::info!("Starting Qt event loop");

    if let Some(app) = app.as_mut() {
        app.exec();
    }

    log::info!("Qt event loop exited");

    lv2::ui::shutdown_gtk_thread();
    exit_now(0);
}
