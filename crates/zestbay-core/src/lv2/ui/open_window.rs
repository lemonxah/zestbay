use super::*;

pub(super) struct UiCStrings {
    pub(super) plugin_uri: CString,
    pub(super) ui_uri: CString,
    pub(super) bundle_path: CString,
    pub(super) binary_path: CString,
}

pub(super) struct OpenedUi {
    pub(super) kind: WindowKind,
    pub(super) target: UiTarget,
    pub(super) idle_iface: Option<&'static Lv2UiIdleInterface>,
    pub(super) ui_handle: *mut c_void,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum OpenFailure {
    Failed,
    Crashed,
}

pub(super) fn send_ui_error(req: &OpenUiRequest, message: String) {
    let _ = req.event_tx.send(PwEvent::Plugin(PluginEvent::PluginError {
        instance_id: Some(req.instance_id),
        message,
        fatal: false,
    }));
}

fn focus_open_window(state: &UiThreadState, instance_id: u64) -> bool {
    if let Some(ws) = state.windows.get(&instance_id) {
        log::info!(
            "Plugin UI already open for instance {} — focusing",
            instance_id
        );
        unsafe {
            match &ws.kind {
                WindowKind::Gtk { window, .. } => {
                    if let Some(gtk) = zestbay_ui_toolkit::loaded_gtk3() {
                        gtk.present(*window);
                    }
                }
                WindowKind::X11 { embed, .. } => embed.raise(),
                WindowKind::External { widget, .. } => {
                    if let Some(show) = (**widget).show {
                        show(*widget);
                    }
                }
            }
        }
        return true;
    }
    false
}

fn port_symbol_indices(plugin: &lilv::plugin::Plugin) -> Vec<(String, usize)> {
    let mut symbol_to_index: Vec<(String, usize)> = Vec::new();
    for i in 0..plugin.ports_count() {
        if let Some(port) = plugin.port_by_index(i)
            && let Some(sym_node) = port.symbol()
            && let Some(sym) = sym_node.as_str()
        {
            symbol_to_index.push((sym.to_string(), i));
        }
    }
    symbol_to_index
}

fn ui_cstrings(req: &OpenUiRequest, selected: SelectedUi) -> Option<UiCStrings> {
    let cstrings = (
        CString::new(req.plugin_uri.as_str()),
        CString::new(selected.uri),
        CString::new(selected.bundle_path),
        CString::new(selected.binary_path),
    );
    match cstrings {
        (Ok(plugin_uri), Ok(ui_uri), Ok(bundle_path), Ok(binary_path)) => {
            Some(UiCStrings {
                plugin_uri,
                ui_uri,
                bundle_path,
                binary_path,
            })
        }
        _ => {
            log::error!("CString error while opening UI for {}", req.plugin_uri);
            None
        }
    }
}

struct ResolvedUi {
    plugin_name: String,
    symbol_to_index: Vec<(String, usize)>,
    kind: UiKind,
    names: UiCStrings,
}

fn resolve_ui(
    req: &OpenUiRequest,
    world: &lilv::World,
    plugin: &lilv::plugin::Plugin,
) -> Option<ResolvedUi> {
    let plugin_name = plugin
        .name()
        .as_str()
        .map(String::from)
        .unwrap_or_else(|| req.plugin_uri.clone());

    let symbol_to_index = port_symbol_indices(plugin);

    let Some(selected) = select_ui(world, plugin) else {
        log::error!("No supported UI found for plugin: {}", req.plugin_uri);
        send_ui_error(
            req,
            format!("No supported UI found for plugin: {}", req.plugin_uri),
        );
        return None;
    };
    let kind = selected.kind();

    log::info!(
        "Opening UI: uri={}, type={}, bundle={}, binary={}",
        selected.uri,
        selected.type_uri,
        selected.bundle_path,
        selected.binary_path
    );

    let names = ui_cstrings(req, selected)?;

    Some(ResolvedUi {
        plugin_name,
        symbol_to_index,
        kind,
        names,
    })
}

fn new_controller(
    req: &OpenUiRequest,
    symbol_to_index: Vec<(String, usize)>,
    closing_flag: &Arc<AtomicBool>,
) -> *mut c_void {
    let instance_id = req.instance_id;

    let has_atom_inputs = !req.port_updates.atom_inputs.is_empty();
    let controller = Box::new(UiController {
        instance_id,
        cmd_tx: req.cmd_tx.clone(),
        symbol_to_index,
        port_updates: if has_atom_inputs {
            Some(req.port_updates.clone())
        } else {
            None
        },
        closing: closing_flag.clone(),
        ui_closed: AtomicBool::new(false),
    });
    Box::into_raw(controller) as *mut c_void
}

pub(super) fn discard_failed_window(
    failure: OpenFailure,
    controller_ptr: *mut c_void,
    features: Box<UiHostFeatures>,
    closing_flag: &AtomicBool,
) {
    match failure {
        OpenFailure::Failed => unsafe {
            drop(Box::from_raw(controller_ptr as *mut UiController));
        },
        OpenFailure::Crashed => {
            closing_flag.store(true, Ordering::Release);
            Box::leak(features);
        }
    }
}

fn register_window(
    state: &mut UiThreadState,
    req: &OpenUiRequest,
    opened: OpenedUi,
    closing_flag: Arc<AtomicBool>,
    controller_ptr: *mut c_void,
    features: Box<UiHostFeatures>,
) {
    let instance_id = req.instance_id;

    if let Ok(mut flags) = closing_flags().lock() {
        flags.insert(instance_id, closing_flag.clone());
    }

    for atom_out in req.port_updates.atom_outputs.iter() {
        atom_out.set_listening(true);
    }

    let timer = new_ui_timer(req, &opened, closing_flag);

    state.windows.insert(
        instance_id,
        WindowState {
            kind: opened.kind,
            controller_ptr,
            timer,
            _features: features,
        },
    );

    open_ui_set().lock().unwrap().insert(instance_id);

    log::info!("Plugin UI window opened for instance {}", instance_id);

    let _ = req
        .event_tx
        .send(PwEvent::Plugin(PluginEvent::PluginUiOpened { instance_id }));
}

pub(super) fn handle_open_window(state: &mut UiThreadState, req: OpenUiRequest) {
    let instance_id = req.instance_id;

    if focus_open_window(state, instance_id) {
        return;
    }

    take_gtk_destroyed(instance_id);

    let (world, plugin) = match crate::lv2::find_in_thread_world(&req.plugin_uri) {
        Some(found) => found,
        None => {
            log::error!("Plugin not found: {}", req.plugin_uri);
            send_ui_error(&req, format!("Plugin not found: {}", req.plugin_uri));
            return;
        }
    };

    let Some(resolved) = resolve_ui(&req, &world, &plugin) else {
        return;
    };

    let closing_flag = Arc::new(AtomicBool::new(false));
    let controller_ptr = new_controller(&req, resolved.symbol_to_index, &closing_flag);

    let mut features = UiHostFeatures::new(
        &req.urid_mapper,
        req.extension_data_fn,
        req.lv2_handle,
        req.sample_rate,
    );

    features.enable_port_map(controller_ptr);

    let opened = unsafe {
        match resolved.kind {
            UiKind::External => {
                features.enable_external_ui(&resolved.plugin_name);
                open_external_ui(&req, &resolved.names, controller_ptr, &features)
            }
            UiKind::Gtk3 => open_gtk_ui(
                &req,
                &resolved.plugin_name,
                &resolved.names,
                controller_ptr,
                &features,
            ),
            UiKind::X11 => open_x11_ui(
                &req,
                &resolved.plugin_name,
                &resolved.names,
                controller_ptr,
                &mut features,
            ),
        }
    };
    let opened = match opened {
        Ok(opened) => opened,
        Err(failure) => {
            discard_failed_window(failure, controller_ptr, features, &closing_flag);
            return;
        }
    };

    register_window(state, &req, opened, closing_flag, controller_ptr, features);
}
