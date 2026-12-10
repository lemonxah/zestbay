use super::*;

pub(super) fn new_host() -> (Box<HostData>, Box<clap_host>) {
    let mut host_data = Box::new(HostData {
        plugin: std::ptr::null(),
        callback_requested: AtomicBool::new(false),
        restart_requested: AtomicBool::new(false),
        flush_requested: AtomicBool::new(false),
        rescan_flags: AtomicU32::new(0),
        latency_changed: AtomicBool::new(false),
    });

    let host_box = Box::new(clap_host {
        clap_version: clap_sys::version::CLAP_VERSION,
        host_data: &mut *host_data as *mut HostData as *mut c_void,
        name: c"ZestBay".as_ptr(),
        vendor: c"ZestBay".as_ptr(),
        url: c"https://github.com/lemonxah/zestbay".as_ptr(),
        version: c"0.1.0".as_ptr(),
        get_extension: Some(host_get_extension),
        request_restart: Some(host_request_restart),
        request_process: Some(host_request_process),
        request_callback: Some(host_request_callback),
    });

    (host_data, host_box)
}

unsafe fn host_data<'a>(host: *const clap_host) -> Option<&'a HostData> {
    unsafe {
        if host.is_null() || (*host).host_data.is_null() {
            None
        } else {
            Some(&*((*host).host_data as *const HostData))
        }
    }
}

static CLAP_HOST_PARAMS: clap_host_params = clap_host_params {
    rescan: Some(host_params_rescan),
    clear: Some(host_params_clear),
    request_flush: Some(host_params_request_flush),
};

static CLAP_HOST_STATE: clap_host_state = clap_host_state {
    mark_dirty: Some(host_state_mark_dirty),
};

static CLAP_HOST_LATENCY: clap_host_latency = clap_host_latency {
    changed: Some(host_latency_changed),
};

static CLAP_HOST_LOG: clap_sys::ext::log::clap_host_log = clap_sys::ext::log::clap_host_log {
    log: Some(host_log),
};

unsafe extern "C" fn host_get_extension(
    _host: *const clap_host,
    extension_id: *const std::ffi::c_char,
) -> *const c_void {
    unsafe {
        if extension_id.is_null() {
            return std::ptr::null();
        }
        let ext_id = CStr::from_ptr(extension_id);
        if ext_id == clap_sys::ext::gui::CLAP_EXT_GUI {
            return &crate::clap::ui::CLAP_HOST_GUI as *const _ as *const c_void;
        }
        if ext_id == clap_sys::ext::timer_support::CLAP_EXT_TIMER_SUPPORT {
            return &crate::clap::ui::CLAP_HOST_TIMER_SUPPORT as *const _ as *const c_void;
        }
        if ext_id == clap_sys::ext::posix_fd_support::CLAP_EXT_POSIX_FD_SUPPORT {
            return &crate::clap::ui::CLAP_HOST_POSIX_FD_SUPPORT as *const _ as *const c_void;
        }
        if ext_id == clap_sys::ext::thread_check::CLAP_EXT_THREAD_CHECK {
            return &crate::clap::ui::CLAP_HOST_THREAD_CHECK as *const _ as *const c_void;
        }
        if ext_id == clap_sys::ext::params::CLAP_EXT_PARAMS {
            return &CLAP_HOST_PARAMS as *const _ as *const c_void;
        }
        if ext_id == clap_sys::ext::state::CLAP_EXT_STATE {
            return &CLAP_HOST_STATE as *const _ as *const c_void;
        }
        if ext_id == CLAP_EXT_LATENCY {
            return &CLAP_HOST_LATENCY as *const _ as *const c_void;
        }
        if ext_id == clap_sys::ext::log::CLAP_EXT_LOG {
            return &CLAP_HOST_LOG as *const _ as *const c_void;
        }
        std::ptr::null()
    }
}

unsafe extern "C" fn host_request_restart(host: *const clap_host) {
    if !threading::is_audio_thread() {
        log::debug!("CLAP: host_request_restart");
    }
    if let Some(hd) = unsafe { host_data(host) } {
        hd.restart_requested.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn host_request_process(_host: *const clap_host) {}

unsafe extern "C" fn host_request_callback(host: *const clap_host) {
    if let Some(hd) = unsafe { host_data(host) } {
        hd.callback_requested.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn host_params_rescan(host: *const clap_host, flags: clap_param_rescan_flags) {
    if let Some(hd) = unsafe { host_data(host) } {
        hd.rescan_flags.fetch_or(flags, Ordering::AcqRel);
    }
}

unsafe extern "C" fn host_params_clear(
    _host: *const clap_host,
    _param_id: clap_id,
    _flags: clap_param_clear_flags,
) {}

unsafe extern "C" fn host_params_request_flush(host: *const clap_host) {
    if let Some(hd) = unsafe { host_data(host) } {
        hd.flush_requested.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn host_latency_changed(host: *const clap_host) {
    if let Some(hd) = unsafe { host_data(host) } {
        hd.latency_changed.store(true, Ordering::Release);
    }
}

unsafe extern "C" fn host_state_mark_dirty(_host: *const clap_host) {}

unsafe extern "C" fn host_log(
    _host: *const clap_host,
    severity: clap_sys::ext::log::clap_log_severity,
    msg: *const std::ffi::c_char,
) {
    use clap_sys::ext::log::*;
    if msg.is_null() || (threading::is_audio_thread() && !threading::is_main_thread()) {
        return;
    }
    let text = unsafe { CStr::from_ptr(msg) }.to_string_lossy();
    match severity {
        CLAP_LOG_DEBUG => log::debug!("CLAP plugin: {}", text),
        CLAP_LOG_INFO => log::info!("CLAP plugin: {}", text),
        CLAP_LOG_WARNING => log::warn!("CLAP plugin: {}", text),
        _ => log::error!("CLAP plugin: {}", text),
    }
}
