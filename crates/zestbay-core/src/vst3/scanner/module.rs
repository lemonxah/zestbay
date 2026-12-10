use super::*;

pub(super) unsafe fn open_module(
    c_path: &CString,
    so_str: &str,
) -> Option<*mut std::ffi::c_void> {
    unsafe {
        let lib = libc::dlopen(c_path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if lib.is_null() {
            let err = std::ffi::CStr::from_ptr(libc::dlerror());
            log::debug!("VST3: dlopen failed for {}: {:?}", so_str, err);
            return None;
        }

        let module_entry_sym = libc::dlsym(lib, c"ModuleEntry".as_ptr());
        if !module_entry_sym.is_null() {
            let module_entry: unsafe extern "system" fn(*mut std::ffi::c_void) -> bool =
                std::mem::transmute(module_entry_sym);
            if !module_entry(lib) {
                log::debug!("VST3: ModuleEntry returned false for {}", so_str);
                libc::dlclose(lib);
                return None;
            }
        }

        Some(lib)
    }
}

pub(super) unsafe fn plugin_factory(
    lib: *mut std::ffi::c_void,
    so_str: &str,
) -> Option<vst3::ComPtr<IPluginFactory>> {
    unsafe {
        let get_factory_sym = libc::dlsym(lib, c"GetPluginFactory".as_ptr());
        if get_factory_sym.is_null() {
            log::debug!("VST3: no GetPluginFactory in {}", so_str);
            call_module_exit(lib);
            libc::dlclose(lib);
            return None;
        }

        let get_factory: unsafe extern "system" fn() -> *mut IPluginFactory =
            std::mem::transmute(get_factory_sym);
        let factory_raw = get_factory();
        if factory_raw.is_null() {
            log::debug!("VST3: GetPluginFactory returned null for {}", so_str);
            call_module_exit(lib);
            libc::dlclose(lib);
            return None;
        }

        match vst3::ComPtr::<IPluginFactory>::from_raw(factory_raw) {
            Some(f) => Some(f),
            None => {
                call_module_exit(lib);
                libc::dlclose(lib);
                None
            }
        }
    }
}

pub(super) unsafe fn call_module_exit(lib: *mut std::ffi::c_void) {
    unsafe {
        let sym = libc::dlsym(lib, c"ModuleExit".as_ptr());
        if !sym.is_null() {
            let module_exit: unsafe extern "system" fn() -> bool = std::mem::transmute(sym);
            module_exit();
        }
    }
}
