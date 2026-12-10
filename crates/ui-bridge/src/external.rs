use super::*;

fn new_external_window(instance_id: u64, sample_rate: f32, title: String) -> Box<PluginUiWindow> {
    let sr_urid = map_uri("http://lv2plug.in/ns/ext/parameters#sampleRate");
    let float_urid = map_uri("http://lv2plug.in/ns/ext/atom#Float");
    let mut win = Box::new(PluginUiWindow {
        display: ptr::null_mut(),
        host_window: 0,
        child_window: 0,
        wm_delete: 0,
        ui_handle: ptr::null_mut(),
        descriptor: ptr::null(),
        idle_iface: None,
        closed: false,
        _lib: ptr::null_mut(),
        controller: UiController { instance_id, ui_closed: AtomicBool::new(false) },
        urid_map: LV2UridMap { handle: ptr::null_mut(), map: urid_map_callback },
        resize: LV2UIResize { handle: ptr::null_mut(), ui_resize: ui_resize_callback },
        sample_rate,
        options: [
            LV2Option { context: 0, subject: 0, key: sr_urid, size: 4, type_: float_urid,
                        value: ptr::null() },
            LV2Option { context: 0, subject: 0, key: 0, size: 0, type_: 0, value: ptr::null() },
        ],
        external: ptr::null_mut(),
        external_host: ExternalUiHost { ui_closed: Some(external_ui_closed), plugin_human_id: ptr::null() },
        human_id: CString::new(title).unwrap_or_default(),
        features: Vec::new(),
        feature_ptrs: Vec::new(),
    });
    win.options[0].value = &win.sample_rate as *const f32 as *const c_void;
    win.external_host.plugin_human_id = win.human_id.as_ptr();
    let host = &mut win.external_host as *mut ExternalUiHost as *mut c_void;
    win.features = vec![
        LV2Feature { uri: LV2_URID_MAP_URI.as_ptr(), data: &mut win.urid_map as *mut _ as *mut c_void },
        LV2Feature { uri: LV2_OPTIONS_URI.as_ptr(), data: win.options.as_ptr() as *mut c_void },
        LV2Feature { uri: LV2_EXTERNAL_UI_HOST_URI.as_ptr(), data: host },
        LV2Feature { uri: LV2_EXTERNAL_UI_DEPRECATED_URI.as_ptr(), data: host },
        LV2Feature { uri: LV2_UI_IDLE_INTERFACE.as_ptr(), data: ptr::null_mut() },
    ];
    win.feature_ptrs = win
        .features
        .iter()
        .map(|f| f as *const LV2Feature)
        .chain(std::iter::once(ptr::null()))
        .collect();
    win
}

pub(super) fn open_external_ui(
    instance_id: u64,
    names: UiNames,
    title: String,
    control_values: Vec<(usize, f32)>,
    sample_rate: f32,
    windows: &mut HashMap<u64, Box<PluginUiWindow>>,
) -> BridgeMessage {
    let failed = |error: String| BridgeMessage::OpenFailed { instance_id, error };

    let mut win = new_external_window(instance_id, sample_rate, title);

    unsafe {
        let (lib, descriptor) = match load_ui_descriptor(&names.binary, &names.ui_uri) {
            Ok(found) => found,
            Err(error) => return failed(error),
        };
        let Some(instantiate_fn) = (*descriptor).instantiate else {
            libc::dlclose(lib);
            return failed("UI cannot be instantiated".into());
        };

        let controller_ptr = &mut win.controller as *mut UiController as *mut c_void;
        let features = win.feature_ptrs.as_ptr();
        let (ui_handle, widget) =
            instantiate_ui(instantiate_fn, descriptor, &names, controller_ptr, features);
        if ui_handle.is_null() {
            libc::dlclose(lib);
            return failed("UI instantiate returned null".into());
        }
        let widget = widget as *mut ExternalUiWidget;
        if widget.is_null() {
            if let Some(cleanup) = (*descriptor).cleanup {
                cleanup(ui_handle);
            }
            return failed("External UI gave no widget".into());
        }

        send_control_values(descriptor, ui_handle, &control_values);

        if let Some(show) = (*widget).show {
            show(widget);
        }

        win.ui_handle = ui_handle;
        win.descriptor = descriptor;
        win.external = widget;
        win._lib = lib;
        windows.insert(instance_id, win);

        BridgeMessage::Opened { instance_id }
    }
}
