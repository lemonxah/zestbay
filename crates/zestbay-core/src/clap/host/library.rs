use super::*;

pub(super) struct ClapLibrary {
    _handle: *mut c_void,
    entry: *const clap_sys::entry::clap_plugin_entry,
    path: String,
}

static LIBRARY_USERS: std::sync::Mutex<Option<std::collections::HashMap<String, usize>>> =
    std::sync::Mutex::new(None);

fn library_acquire(path: &str) -> bool {
    let mut guard = LIBRARY_USERS.lock().unwrap_or_else(|e| e.into_inner());
    let count = guard.get_or_insert_with(Default::default).entry(path.to_string()).or_insert(0);
    *count += 1;
    *count == 1
}

fn library_release(path: &str) -> bool {
    let mut guard = LIBRARY_USERS.lock().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(Default::default);
    match map.get_mut(path) {
        Some(count) if *count > 1 => {
            *count -= 1;
            false
        }
        Some(_) => {
            map.remove(path);
            true
        }
        None => false,
    }
}

impl ClapLibrary {
    pub(super) unsafe fn open(clap_path: &str, c_path: &CStr) -> Option<Self> {
        unsafe {
            let handle = libc::dlopen(c_path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
            if handle.is_null() {
                log::error!("CLAP: dlopen failed for {}", clap_path);
                return None;
            }

            let entry_ptr = libc::dlsym(handle, c"clap_entry".as_ptr());
            if entry_ptr.is_null() {
                log::error!("CLAP: no clap_entry in {}", clap_path);
                libc::dlclose(handle);
                return None;
            }

            let entry = entry_ptr as *const clap_sys::entry::clap_plugin_entry;
            let entry_ref = &*entry;

            if library_acquire(clap_path)
                && let Some(init_fn) = entry_ref.init
                && !init_fn(c_path.as_ptr())
            {
                log::error!("CLAP: init failed for {}", clap_path);
                library_release(clap_path);
                libc::dlclose(handle);
                return None;
            }

            Some(ClapLibrary {
                _handle: handle,
                entry,
                path: clap_path.to_string(),
            })
        }
    }

    pub(super) unsafe fn plugin_factory(
        &self,
    ) -> Option<&clap_sys::factory::plugin_factory::clap_plugin_factory> {
        unsafe {
            let entry_ref = &*self.entry;
            let factory_ptr = entry_ref.get_factory?(
                clap_sys::factory::plugin_factory::CLAP_PLUGIN_FACTORY_ID.as_ptr(),
            );
            if factory_ptr.is_null() {
                log::error!("CLAP: no plugin factory in {}", self.path);
                return None;
            }
            let factory =
                &*(factory_ptr as *const clap_sys::factory::plugin_factory::clap_plugin_factory);
            Some(factory)
        }
    }
}

impl Drop for ClapLibrary {
    fn drop(&mut self) {
        if !library_release(&self.path) {
            return;
        }
        let entry = unsafe { &*self.entry };
        if let Some(deinit) = entry.deinit {
            unsafe {
                deinit();
            }
        }
    }
}
