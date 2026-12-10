use std::pin::Pin;
use std::sync::atomic::Ordering;

use cxx::UniquePtr;
use cxx_qt::casting::Upcast;
use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QQmlEngine, QString, QUrl};

use crate::cli::{self, Cli};
use crate::nsm::{self, Nsm};
use crate::{SAFE_MODE, exit_now, plugin, session};

#[link(name = "X11")]
unsafe extern "C" {
    fn XInitThreads() -> std::os::raw::c_int;
}

pub(super) fn run_plugin_scan_if_requested(args: &[String]) {
    if args.get(1).is_some_and(|arg| arg == "--scan-plugin") {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("warn")).init();
        plugin::sandbox::run_scan_main(&args[2..]);
    }
}

pub(super) fn init_x11_threads() {
    if unsafe { XInitThreads() } == 0 {
        eprintln!("XInitThreads failed; X11 plugin UIs may be unstable");
    }
}

pub(super) fn force_gtk_onto_x11() {
    unsafe { std::env::set_var("GDK_BACKEND", "x11") };
}

pub(super) fn run_plugin_host_if_requested(args: &[String]) {
    if args.get(1).is_some_and(|arg| arg == "--host-plugin") {
        env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info")).init();
        plugin::host_process::run_host_main(&args[2..]);
    }
}

pub(super) fn parse_command_line() -> Cli {
    <cli::Cli as clap::Parser>::parse()
}

pub(super) fn print_completions_if_requested(cli: &Cli) {
    if let Some(shell) = cli.completions {
        cli::print_completions(shell);
        exit_now(0);
    }
}

pub(super) fn export_log_filter(log_filter: Option<&str>) {
    if let Some(filter) = log_filter {
        unsafe { std::env::set_var("RUST_LOG", filter) };
    }
}

pub(super) fn select_basic_quick_controls_style() {
    unsafe { std::env::set_var("QT_QUICK_CONTROLS_STYLE", "Basic") };
}

pub(super) fn init_logging(log_filter: Option<&str>) {
    match log_filter {
        Some(filter) => env_logger::Builder::new().parse_filters(filter).init(),
        None => {
            env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
                .init()
        }
    }
}

pub(super) fn apply_storage_flags(cli: &Cli) {
    if let Some(dir) = &cli.config_dir {
        session::set_root_dir(dir.clone());
    }
    if cli.no_save {
        session::set_read_only(true);
    }
    plugin::paths::set_overrides(cli.plugin_path_overrides(), cli.no_standard_plugin_paths);
}

pub(super) fn answer_list_requests(cli: &Cli) {
    if cli.list_sessions {
        cli::print_sessions();
        exit_now(0);
    }
    if cli.list_plugin_paths {
        plugin::paths::set_config(cli::load_saved_plugin_paths());
        cli::print_plugin_paths();
        exit_now(0);
    }
}

pub(super) fn join_session_manager() -> Option<&'static Nsm> {
    match nsm::start() {
        Ok(found) => found,
        Err(e) => {
            log::error!("{e}");
            eprintln!("zestbay: {e}");
            None
        }
    }
}

pub(super) fn hand_over_to_running_instance(cli: &Cli, managed: Option<&'static Nsm>) {
    if managed.is_none() {
        let control_socket = zestbay_ctl::socket_path(Some(&session::root_dir()));
        if zestbay_ctl::is_running(&control_socket) {
            cli::hand_over(cli, &control_socket);
        }
    }
}

pub(super) fn choose_session(cli: &Cli, managed: Option<&'static Nsm>) -> session::Choice {
    match managed {
        Some(nsm) => {
            if cli.session.is_some() || cli.session_path.is_some() {
                log::warn!("Started by a session manager: ignoring --session and --session-path");
            }
            session::Choice::Path(nsm.path.clone())
        }
        None => cli.session_choice(),
    }
}

pub(super) fn open_session(choice: session::Choice, managed: Option<&'static Nsm>) {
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
}

pub(super) fn announce_run_flags(cli: &Cli) {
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
}

pub(super) fn store_run_options(cli: &Cli, managed: Option<&'static Nsm>) {
    let mut options = cli.options();
    if let Some(nsm) = managed {
        let visible = nsm::gui_visible(&session::dir());
        options.start_hidden = Some(!visible);
        nsm.report_gui(visible);
    }
    cli::set_options(options);
}

pub(super) fn create_qt_application() -> UniquePtr<QGuiApplication> {
    let app = QGuiApplication::new();

    QGuiApplication::set_desktop_file_name(&QString::from("zestbay"));

    app
}

pub(super) fn create_qml_engine() -> UniquePtr<QQmlApplicationEngine> {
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

    engine
}

pub(super) fn load_main_qml(engine: &mut UniquePtr<QQmlApplicationEngine>) {
    let url = QUrl::from("qrc:/qt/qml/ZestBay/qml/main.qml");
    log::info!("Loading QML from: {:?}", url.to_string());
    if let Some(engine) = engine.as_mut() {
        engine.load(&url);
    }
}

pub(super) fn log_qml_quit(engine: &mut UniquePtr<QQmlApplicationEngine>) {
    if let Some(engine) = engine.as_mut() {
        let engine: Pin<&mut QQmlEngine> = engine.upcast_pin();
        engine
            .on_quit(|_| {
                log::info!("QML engine quit signal received");
            })
            .release();
    }
}

pub(super) fn run_qt_event_loop(app: &mut UniquePtr<QGuiApplication>) {
    log::info!("Starting Qt event loop");

    if let Some(app) = app.as_mut() {
        app.exec();
    }

    log::info!("Qt event loop exited");
}
