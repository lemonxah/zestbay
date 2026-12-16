mod app_start;
mod cli;
mod color_scheme;
mod control;
mod extensions;
mod hw_memory;
mod key_bindings;
mod restart;
mod shortcuts;
mod layout;
mod notify;
mod nsm;
mod osc;
mod osd;
mod patchbay;
mod presets;
mod subgraph;
mod theme_css;
mod tray;
mod tray_icon;
mod ui;
mod volume;

use zestbay_core::{exit_now, ladspa, lv2, midi, pipewire, plugin, session, tempo, vst3};

use std::sync::atomic::AtomicBool;

pub static SAFE_MODE: AtomicBool = AtomicBool::new(false);

pub static PLUGINS_FROZEN: AtomicBool = AtomicBool::new(false);

fn main() {
    let args: Vec<String> = std::env::args().collect();
    app_start::run_plugin_scan_if_requested(&args);
    app_start::init_x11_threads();
    app_start::force_gtk_onto_x11();
    app_start::run_plugin_host_if_requested(&args);

    restart::remember_args();
    restart::wait_for_previous();

    let cli = app_start::parse_command_line();
    app_start::print_completions_if_requested(&cli);

    let log_filter = cli.log_filter();
    app_start::export_log_filter(log_filter.as_deref());
    app_start::select_basic_quick_controls_style();
    app_start::init_logging(log_filter.as_deref());

    app_start::apply_storage_flags(&cli);
    app_start::answer_list_requests(&cli);

    let managed = app_start::join_session_manager();
    app_start::hand_over_to_running_instance(&cli, managed);

    color_scheme::start();

    let choice = app_start::choose_session(&cli, managed);
    app_start::open_session(choice, managed);
    session::adopt_stray_plugin_state();

    app_start::announce_run_flags(&cli);
    app_start::store_run_options(&cli, managed);

    log::info!("Starting ZestBay");

    let mut app = app_start::create_qt_application();
    let mut engine = app_start::create_qml_engine();
    app_start::load_main_qml(&mut engine);
    app_start::log_qml_quit(&mut engine);
    app_start::run_qt_event_loop(&mut app);

    lv2::ui::shutdown_ui_thread();
    exit_now(0);
}
