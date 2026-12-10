use super::*;

struct HostWindow {
    display: *mut c_void,
    host_window: c_ulong,
    wm_delete: c_ulong,
}

fn create_host_window(title: String) -> Result<HostWindow, String> {
    unsafe {
        let display = XOpenDisplay(ptr::null());
        if display.is_null() {
            return Err("XOpenDisplay failed".into());
        }

        let screen = XDefaultScreen(display);
        let depth = XDefaultDepth(display, screen);
        let visual = XDefaultVisual(display, screen);
        let root = XDefaultRootWindow(display);

        let mut attr: XSetWindowAttributes = std::mem::zeroed();
        attr.border_pixel = 0;
        attr.event_mask = KEY_PRESS_MASK | KEY_RELEASE_MASK | FOCUS_CHANGE_MASK
            | STRUCTURE_NOTIFY_MASK | SUBSTRUCTURE_NOTIFY_MASK;

        let host_window = XCreateWindow(
            display, root, 0, 0, 300, 300, 0,
            depth, INPUT_OUTPUT, visual,
            CW_BORDER_PIXEL | CW_EVENT_MASK, &mut attr,
        );

        if host_window == 0 {
            XCloseDisplay(display);
            return Err("XCreateWindow failed".into());
        }

        let c_title = CString::new(title).unwrap_or_else(|_| c"ZestBay Plugin".to_owned());
        XStoreName(display, host_window, c_title.as_ptr());

        let wm_delete = XInternAtom(display, c"WM_DELETE_WINDOW".as_ptr(), 0);
        let mut protocols = [wm_delete];
        XSetWMProtocols(display, host_window, protocols.as_mut_ptr(), 1);

        let wt = XInternAtom(display, c"_NET_WM_WINDOW_TYPE".as_ptr(), 0);
        let wt_dialog = XInternAtom(display, c"_NET_WM_WINDOW_TYPE_DIALOG".as_ptr(), 0);
        let wt_normal = XInternAtom(display, c"_NET_WM_WINDOW_TYPE_NORMAL".as_ptr(), 0);
        let wt_values = [wt_dialog, wt_normal];
        XChangeProperty(display, host_window, wt, XA_ATOM, 32, PROP_MODE_REPLACE,
                        wt_values.as_ptr() as *const u8, 2);

        let pid = libc::getpid() as c_ulong;
        let nwp = XInternAtom(display, c"_NET_WM_PID".as_ptr(), 0);
        XChangeProperty(display, host_window, nwp, XA_CARDINAL, 32, PROP_MODE_REPLACE,
                        &pid as *const c_ulong as *const u8, 1);

        Ok(HostWindow { display, host_window, wm_delete })
    }
}

unsafe fn destroy_host_window(display: *mut c_void, host_window: c_ulong) {
    unsafe {
        XDestroyWindow(display, host_window);
        XCloseDisplay(display);
    }
}

fn new_embedded_window(instance_id: u64, sample_rate: f32, host: &HostWindow) -> Box<PluginUiWindow> {
    let &HostWindow { display, host_window, wm_delete } = host;
    let sr_urid = map_uri("http://lv2plug.in/ns/ext/parameters#sampleRate");
    let float_urid = map_uri("http://lv2plug.in/ns/ext/atom#Float");
    let mut win = Box::new(PluginUiWindow {
        display,
        host_window,
        child_window: 0,
        wm_delete,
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
        external_host: ExternalUiHost { ui_closed: None, plugin_human_id: ptr::null() },
        human_id: CString::default(),
        features: Vec::new(),
        feature_ptrs: Vec::new(),
    });
    let win_ptr: *mut PluginUiWindow = &mut *win;
    win.resize.handle = win_ptr as *mut c_void;
    win.options[0].value = &win.sample_rate as *const f32 as *const c_void;
    win.features = vec![
        LV2Feature { uri: LV2_URID_MAP_URI.as_ptr(), data: &mut win.urid_map as *mut _ as *mut c_void },
        LV2Feature { uri: LV2_UI_PARENT_URI.as_ptr(), data: host_window as *mut c_void },
        LV2Feature { uri: LV2_UI_RESIZE_URI.as_ptr(), data: &mut win.resize as *mut _ as *mut c_void },
        LV2Feature { uri: LV2_OPTIONS_URI.as_ptr(), data: win.options.as_ptr() as *mut c_void },
    ];
    win.feature_ptrs = win
        .features
        .iter()
        .map(|f| f as *const LV2Feature)
        .chain(std::iter::once(ptr::null()))
        .collect();
    win
}

unsafe fn idle_interface(
    ui_descriptor: *const LV2UI_Descriptor,
) -> Option<*const LV2UiIdleInterface> {
    unsafe {
        if let Some(ext_data) = (*ui_descriptor).extension_data {
            let ext = ext_data(LV2_UI_IDLE_INTERFACE.as_ptr());
            if ext.is_null() { None } else { Some(ext as *const LV2UiIdleInterface) }
        } else {
            None
        }
    }
}

unsafe fn show_host_window(display: *mut c_void, host_window: c_ulong) -> c_ulong {
    unsafe {
        let child = find_child_window(display, host_window);
        if child != 0 {
            let mut wa: XWindowAttributes = std::mem::zeroed();
            if XGetWindowAttributes(display, child, &mut wa) != 0 && wa.width > 0 && wa.height > 0 {
                XResizeWindow(display, host_window, wa.width as c_uint, wa.height as c_uint);
            }
        }

        XMapRaised(display, host_window);
        XSync(display, 0);
        child
    }
}

pub(super) fn open_embedded_ui(
    instance_id: u64,
    names: UiNames,
    title: String,
    control_values: Vec<(usize, f32)>,
    sample_rate: f32,
    windows: &mut HashMap<u64, Box<PluginUiWindow>>,
) -> BridgeMessage {
    let failed = |error: String| BridgeMessage::OpenFailed { instance_id, error };

    let host = match create_host_window(title) {
        Ok(host) => host,
        Err(error) => return failed(error),
    };
    let HostWindow { display, host_window, .. } = host;
    let mut win = new_embedded_window(instance_id, sample_rate, &host);

    unsafe {
        let (lib, ui_descriptor) = match load_ui_descriptor(&names.binary, &names.ui_uri) {
            Ok(found) => found,
            Err(error) => {
                destroy_host_window(display, host_window);
                return failed(error);
            }
        };

        let controller_ptr = &mut win.controller as *mut UiController as *mut c_void;
        let features = win.feature_ptrs.as_ptr();
        let ui_handle = if let Some(instantiate_fn) = (*ui_descriptor).instantiate {
            instantiate_ui(instantiate_fn, ui_descriptor, &names, controller_ptr, features).0
        } else {
            ptr::null_mut()
        };

        if ui_handle.is_null() {
            libc::dlclose(lib);
            destroy_host_window(display, host_window);
            return failed("UI instantiate returned null".into());
        }

        let idle_iface = idle_interface(ui_descriptor);
        send_control_values(ui_descriptor, ui_handle, &control_values);
        let child = show_host_window(display, host_window);

        win.ui_handle = ui_handle;
        win.descriptor = ui_descriptor;
        win.idle_iface = idle_iface;
        win.child_window = child;
        win._lib = lib;

        windows.insert(instance_id, win);

        BridgeMessage::Opened { instance_id }
    }
}
