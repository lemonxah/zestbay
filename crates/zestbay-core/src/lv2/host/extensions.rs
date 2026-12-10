use super::*;

pub(super) struct Extensions {
    pub(super) extension_data_fn: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
    pub(super) worker: Option<Lv2Worker>,
    pub(super) unused_worker_setup: Option<Lv2WorkerSetup>,
    pub(super) state_iface: Option<std::ptr::NonNull<LV2_State_Interface>>,
}

impl Extensions {
    pub(super) unsafe fn query(
        instance: &lilv::instance::Instance,
        lv2_handle: *mut c_void,
        plugin_info: &Lv2PluginInfo,
        worker_setup: Option<Lv2WorkerSetup>,
    ) -> Self {
        let has_extension_data = instance.descriptor().is_some_and(|d| {
            let raw: *const () =
                unsafe { *(std::ptr::addr_of!(d.extension_data) as *const *const ()) };
            !raw.is_null()
        });

        let extension_data_fn: Option<unsafe extern "C" fn(*const c_char) -> *const c_void> =
            if has_extension_data {
                instance
                    .descriptor()
                    .map(|d| unsafe { std::mem::transmute(d.extension_data) })
            } else {
                None
            };

        let (worker, unused_worker_setup) = unsafe {
            start_worker(instance, has_extension_data, lv2_handle, plugin_info, worker_setup)
        };
        let state_iface = unsafe { state_interface(instance, has_extension_data, plugin_info) };

        Extensions {
            extension_data_fn,
            worker,
            unused_worker_setup,
            state_iface,
        }
    }
}

unsafe fn start_worker(
    instance: &lilv::instance::Instance,
    has_extension_data: bool,
    lv2_handle: *mut c_void,
    plugin_info: &Lv2PluginInfo,
    worker_setup: Option<Lv2WorkerSetup>,
) -> (Option<Lv2Worker>, Option<Lv2WorkerSetup>) {
    let worker_required = plugin_info
        .required_features
        .iter()
        .any(|f| f == "http://lv2plug.in/ns/ext/worker#schedule");

    let mut unused_worker_setup = None;
    let worker = if let Some(ws) = worker_setup {
        let worker_iface_ptr: Option<std::ptr::NonNull<LV2_Worker_Interface>> =
            if has_extension_data {
                unsafe {
                    instance
                        .extension_data::<LV2_Worker_Interface>(LV2_WORKER_INTERFACE_URI)
                }
            } else {
                None
            };
        match worker_iface_ptr {
            Some(iface_ptr) => {
                log::info!("LV2 worker: activating for plugin '{}'", plugin_info.name);
                Some(unsafe { ws.activate(lv2_handle, iface_ptr.as_ptr()) })
            }
            None => {
                if worker_required {
                    log::warn!(
                        "LV2 worker: plugin '{}' requires worker but provides no interface",
                        plugin_info.name
                    );
                }
                unused_worker_setup = Some(ws);
                None
            }
        }
    } else {
        None
    };
    (worker, unused_worker_setup)
}

unsafe fn state_interface(
    instance: &lilv::instance::Instance,
    has_extension_data: bool,
    plugin_info: &Lv2PluginInfo,
) -> Option<std::ptr::NonNull<LV2_State_Interface>> {
    let state_iface: Option<std::ptr::NonNull<LV2_State_Interface>> = if has_extension_data {
        unsafe { instance.extension_data::<LV2_State_Interface>(LV2_STATE__INTERFACE) }
    } else {
        None
    };
    if state_iface.is_some() {
        log::info!(
            "LV2 state: plugin '{}' provides state interface",
            plugin_info.name
        );
    }
    state_iface
}
