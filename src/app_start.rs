use std::sync::atomic::Ordering;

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

pub(super) fn init_logging(log_filter: Option<&str>) {
    let mut builder = env_logger::Builder::new();
    builder.filter_module("iced_winit", log::LevelFilter::Warn);
    match log_filter {
        Some(filter) => builder.parse_filters(filter),
        None => builder.parse_env(env_logger::Env::default().default_filter_or("info")),
    };
    let logger = builder.build();
    log::set_max_level(logger.filter().max(log::LevelFilter::Info));
    let _ = log::set_boxed_logger(Box::new(crate::renderer::CardWatcher(logger)));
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
