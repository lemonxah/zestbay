use super::*;

pub(super) struct Vst3Library {
    _handle: *mut std::ffi::c_void,
}

impl Vst3Library {
    pub(super) unsafe fn open(so_str: &str) -> Option<Self> {
        unsafe {
            let c_path = CString::new(so_str).ok()?;

            let handle = libc::dlopen(c_path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            if handle.is_null() {
                log::error!("VST3: dlopen failed for {}", so_str);
                return None;
            }

            let module_entry_sym = libc::dlsym(handle, c"ModuleEntry".as_ptr());
            if !module_entry_sym.is_null() {
                let module_entry: unsafe extern "system" fn(*mut std::ffi::c_void) -> bool =
                    std::mem::transmute(module_entry_sym);
                if !module_entry(handle) {
                    log::error!("VST3: ModuleEntry failed for {}", so_str);
                    libc::dlclose(handle);
                    return None;
                }
            }

            Some(Vst3Library { _handle: handle })
        }
    }

    pub(super) unsafe fn plugin_factory(&self, so_str: &str) -> Option<vst3::ComPtr<IPluginFactory>> {
        unsafe {
            let get_factory_sym = libc::dlsym(self._handle, c"GetPluginFactory".as_ptr());
            if get_factory_sym.is_null() {
                log::error!("VST3: no GetPluginFactory in {}", so_str);
                return None;
            }

            let get_factory: unsafe extern "system" fn() -> *mut IPluginFactory =
                std::mem::transmute(get_factory_sym);
            let factory_raw = get_factory();
            if factory_raw.is_null() {
                log::error!("VST3: GetPluginFactory returned null for {}", so_str);
                return None;
            }

            vst3::ComPtr::<IPluginFactory>::from_raw(factory_raw)
        }
    }
}

impl Drop for Vst3Library {
    fn drop(&mut self) {
        unsafe {
            let sym = libc::dlsym(self._handle, c"ModuleExit".as_ptr());
            if !sym.is_null() {
                let module_exit: unsafe extern "system" fn() -> bool = std::mem::transmute(sym);
                module_exit();
            }
        }
    }
}
