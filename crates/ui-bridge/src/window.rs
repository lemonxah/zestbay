use super::*;

use zestbay_ui_toolkit::{EmbedWindow, Lv2UiResize};

pub(super) struct UiController {
    pub(super) instance_id: u64,
    pub(super) ui_closed: AtomicBool,
}

pub(super) struct PluginUiWindow {
    pub(super) embed: Option<Box<EmbedWindow>>,
    pub(super) gtk_window: *mut c_void,
    pub(super) gtk_destroyed: AtomicBool,
    pub(super) ui_handle: *mut c_void,
    pub(super) descriptor: *const LV2UI_Descriptor,
    pub(super) idle_iface: Option<*const LV2UiIdleInterface>,
    pub(super) closed: bool,
    pub(super) _lib: *mut c_void,
    pub(super) controller: UiController,
    pub(super) urid_map: LV2UridMap,
    pub(super) resize: Option<Lv2UiResize>,
    pub(super) sample_rate: f32,
    pub(super) options: [LV2Option; 2],
    pub(super) external: *mut ExternalUiWidget,
    pub(super) external_host: ExternalUiHost,
    pub(super) human_id: CString,
    pub(super) features: Vec<LV2Feature>,
    pub(super) feature_ptrs: Vec<*const LV2Feature>,
}

impl PluginUiWindow {
    pub(super) fn new(instance_id: u64, sample_rate: f32, human_id: CString) -> Box<Self> {
        let sr_urid = map_uri("http://lv2plug.in/ns/ext/parameters#sampleRate");
        let float_urid = map_uri("http://lv2plug.in/ns/ext/atom#Float");
        let mut win = Box::new(PluginUiWindow {
            embed: None,
            gtk_window: ptr::null_mut(),
            gtk_destroyed: AtomicBool::new(false),
            ui_handle: ptr::null_mut(),
            descriptor: ptr::null(),
            idle_iface: None,
            closed: false,
            _lib: ptr::null_mut(),
            controller: UiController { instance_id, ui_closed: AtomicBool::new(false) },
            urid_map: LV2UridMap { handle: ptr::null_mut(), map: urid_map_callback },
            resize: None,
            sample_rate,
            options: [
                LV2Option { context: 0, subject: 0, key: sr_urid, size: 4, type_: float_urid,
                            value: ptr::null() },
                LV2Option { context: 0, subject: 0, key: 0, size: 0, type_: 0, value: ptr::null() },
            ],
            external: ptr::null_mut(),
            external_host: ExternalUiHost { ui_closed: None, plugin_human_id: ptr::null() },
            human_id,
            features: Vec::new(),
            feature_ptrs: Vec::new(),
        });
        win.options[0].value = &win.sample_rate as *const f32 as *const c_void;
        win.features = vec![
            LV2Feature { uri: LV2_URID_MAP_URI.as_ptr(), data: &mut win.urid_map as *mut _ as *mut c_void },
            LV2Feature { uri: LV2_OPTIONS_URI.as_ptr(), data: win.options.as_ptr() as *mut c_void },
            LV2Feature { uri: LV2_UI_IDLE_INTERFACE.as_ptr(), data: ptr::null_mut() },
        ];
        win
    }

    pub(super) fn add_feature(&mut self, uri: &'static CStr, data: *mut c_void) {
        self.features.push(LV2Feature { uri: uri.as_ptr(), data });
    }

    pub(super) fn feature_list(&mut self) -> *const *const LV2Feature {
        self.feature_ptrs = self
            .features
            .iter()
            .map(|f| f as *const LV2Feature)
            .chain(std::iter::once(ptr::null()))
            .collect();
        self.feature_ptrs.as_ptr()
    }

    pub(super) fn controller_ptr(&mut self) -> *mut c_void {
        &mut self.controller as *mut UiController as *mut c_void
    }
}

pub(super) unsafe fn idle_interface(
    ui_descriptor: *const LV2UI_Descriptor,
) -> Option<*const LV2UiIdleInterface> {
    unsafe {
        let ext_data = (*ui_descriptor).extension_data?;
        let ext = ext_data(LV2_UI_IDLE_INTERFACE.as_ptr());
        if ext.is_null() { None } else { Some(ext as *const LV2UiIdleInterface) }
    }
}

pub(super) fn idle_window(win: &mut PluginUiWindow) {
    unsafe {
        if let Some(embed) = &win.embed
            && embed.pump()
        {
            win.closed = true;
        }

        if win.gtk_destroyed.load(Ordering::Acquire) {
            win.closed = true;
        }

        if !win.closed
            && let Some(iface) = win.idle_iface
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
        if !win.gtk_window.is_null() {
            if !win.gtk_destroyed.load(Ordering::Acquire)
                && let Some(gtk) = zestbay_ui_toolkit::loaded_gtk3()
            {
                gtk.destroy(win.gtk_window);
            }
            win.gtk_window = ptr::null_mut();
        }
        if !win.ui_handle.is_null()
            && !win.descriptor.is_null()
            && let Some(cleanup) = (*win.descriptor).cleanup
        {
            cleanup(win.ui_handle);
        }
        win.ui_handle = ptr::null_mut();
        win.embed = None;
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
