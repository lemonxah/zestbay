use super::*;

pub(super) struct UiController {
    pub(super) instance_id: u64,
    pub(super) ui_closed: AtomicBool,
}

pub(super) struct PluginUiWindow {
    pub(super) display: *mut c_void,
    pub(super) host_window: c_ulong,
    pub(super) child_window: c_ulong,
    pub(super) wm_delete: c_ulong,
    pub(super) ui_handle: *mut c_void,
    pub(super) descriptor: *const LV2UI_Descriptor,
    pub(super) idle_iface: Option<*const LV2UiIdleInterface>,
    pub(super) closed: bool,
    pub(super) _lib: *mut c_void,
    pub(super) controller: UiController,
    pub(super) urid_map: LV2UridMap,
    pub(super) resize: LV2UIResize,
    pub(super) sample_rate: f32,
    pub(super) options: [LV2Option; 2],
    pub(super) external: *mut ExternalUiWidget,
    pub(super) external_host: ExternalUiHost,
    pub(super) human_id: CString,
    pub(super) features: Vec<LV2Feature>,
    pub(super) feature_ptrs: Vec<*const LV2Feature>,
}

pub(super) fn find_child_window(display: *mut c_void, parent: c_ulong) -> c_ulong {
    unsafe {
        let mut root: c_ulong = 0;
        let mut par: c_ulong = 0;
        let mut children: *mut c_ulong = ptr::null_mut();
        let mut nchildren: c_uint = 0;

        if XQueryTree(display, parent, &mut root, &mut par, &mut children, &mut nchildren) != 0
            && nchildren > 0 && !children.is_null()
        {
            let child = *children;
            XFree(children as *mut c_void);
            child
        } else {
            if !children.is_null() { XFree(children as *mut c_void); }
            0
        }
    }
}

pub(super) fn idle_window(win: &mut PluginUiWindow) {
    unsafe {
        while !win.display.is_null() && XPending(win.display) > 0 {
            let mut event: XEvent = std::mem::zeroed();
            XNextEvent(win.display, &mut event);

            match event.type_() {
                CONFIGURE_NOTIFY => {
                    let cfg = &*(&event as *const XEvent as *const XConfigureEvent);
                    if cfg.window != win.host_window && cfg.width > 0 && cfg.height > 0 {
                        if win.child_window == 0 { win.child_window = cfg.window; }
                        XResizeWindow(win.display, win.host_window, cfg.width as c_uint, cfg.height as c_uint);
                    }
                }
                CLIENT_MESSAGE => {
                    let cm = &*(&event as *const XEvent as *const XClientMessageEvent);
                    if cm.data_l[0] == win.wm_delete {
                        win.closed = true;
                        XUnmapWindow(win.display, win.host_window);
                    }
                }
                FOCUS_IN => {
                    if win.child_window == 0 {
                        win.child_window = find_child_window(win.display, win.host_window);
                    }
                    if win.child_window != 0 {
                        let mut wa: XWindowAttributes = std::mem::zeroed();
                        if XGetWindowAttributes(win.display, win.child_window, &mut wa) != 0
                            && wa.map_state == IS_VIEWABLE
                        {
                            XSetInputFocus(win.display, win.child_window, 1, 0);
                        }
                    }
                }
                _ => {}
            }
        }

        if let Some(iface) = win.idle_iface
            && let Some(idle_fn) = (*iface).idle
            && idle_fn(win.ui_handle) != 0
        {
            win.closed = true;
        }

        if !win.external.is_null()
            && !win.closed
            && !win.controller.ui_closed.load(Ordering::Acquire)
            && let Some(run) = (*win.external).run
        {
            run(win.external);
        }
        if win.controller.ui_closed.load(Ordering::Acquire) {
            win.closed = true;
        }
    }
}

pub(super) fn close_window(win: &mut PluginUiWindow) {
    unsafe {
        if !win.external.is_null()
            && !win.ui_handle.is_null()
            && !win.controller.ui_closed.load(Ordering::Acquire)
            && let Some(hide) = (*win.external).hide
        {
            hide(win.external);
        }
        win.external = ptr::null_mut();
        if !win.ui_handle.is_null()
            && !win.descriptor.is_null()
            && let Some(cleanup) = (*win.descriptor).cleanup
        {
            cleanup(win.ui_handle);
        }
        win.ui_handle = ptr::null_mut();
        if !win.display.is_null() {
            XDestroyWindow(win.display, win.host_window);
            win.host_window = 0;
            XCloseDisplay(win.display);
            win.display = ptr::null_mut();
        }
    }
}

pub(super) fn port_event(win: &PluginUiWindow, port_index: usize, value: f32) {
    unsafe {
        if win.ui_handle.is_null() || win.descriptor.is_null() {
            return;
        }
        if let Some(pe) = (*win.descriptor).port_event {
            pe(win.ui_handle, port_index as c_uint,
               std::mem::size_of::<f32>() as c_uint,
               0, &value as *const f32 as *const c_void);
        }
    }
}
