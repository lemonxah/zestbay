use super::*;

pub(crate) fn scan_clap_file(path: &Path, plugins: &mut Vec<PluginInfo>) {
    let path_str = match path.to_str() {
        Some(s) => s,
        None => return,
    };

    log::debug!("CLAP: loading {}", path_str);

    let c_path = match CString::new(path_str) {
        Ok(p) => p,
        Err(_) => return,
    };

    unsafe {
        let Some((lib, entry)) = open_entry(path_str, &c_path) else {
            return;
        };
        if !init_entry(lib, entry, path_str, &c_path) {
            return;
        }
        let Some(factory) = plugin_factory(lib, entry) else {
            return;
        };

        let count = match factory.get_plugin_count {
            Some(f) => f(factory),
            None => 0,
        };

        for i in 0..count {
            let desc_ptr = match factory.get_plugin_descriptor {
                Some(f) => f(factory, i),
                None => continue,
            };
            if desc_ptr.is_null() {
                continue;
            }
            let desc = &*desc_ptr;
            if let Some(info) = describe_plugin(desc, path_str) {
                plugins.push(info);
            }
        }

        if let Some(deinit) = entry.deinit {
            deinit();
        }
    }
}

unsafe fn open_entry<'a>(
    path_str: &str,
    c_path: &CStr,
) -> Option<(*mut libc::c_void, &'a clap_sys::entry::clap_plugin_entry)> {
    unsafe {
        let lib = libc::dlopen(c_path.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if lib.is_null() {
            let err = CStr::from_ptr(libc::dlerror());
            log::debug!("CLAP: dlopen failed for {}: {:?}", path_str, err);
            return None;
        }

        let entry_ptr = libc::dlsym(lib, c"clap_entry".as_ptr());
        if entry_ptr.is_null() {
            log::debug!("CLAP: no clap_entry in {}", path_str);
            libc::dlclose(lib);
            return None;
        }

        let entry = &*(entry_ptr as *const clap_sys::entry::clap_plugin_entry);

        if entry.clap_version.major < 1 {
            log::debug!("CLAP: unsupported version in {}", path_str);
            libc::dlclose(lib);
            return None;
        }

        Some((lib, entry))
    }
}

unsafe fn init_entry(
    lib: *mut libc::c_void,
    entry: &clap_sys::entry::clap_plugin_entry,
    path_str: &str,
    c_path: &CStr,
) -> bool {
    unsafe {
        let init_ok = match entry.init {
            Some(init_fn) => init_fn(c_path.as_ptr()),
            None => {
                libc::dlclose(lib);
                return false;
            }
        };

        if !init_ok {
            log::warn!("CLAP: init() returned false for {}", path_str);
            if let Some(deinit) = entry.deinit {
                deinit();
            }
            libc::dlclose(lib);
            return false;
        }

        true
    }
}

unsafe fn plugin_factory<'a>(
    lib: *mut libc::c_void,
    entry: &clap_sys::entry::clap_plugin_entry,
) -> Option<&'a clap_sys::factory::plugin_factory::clap_plugin_factory> {
    unsafe {
        let factory_ptr = match entry.get_factory {
            Some(get_factory) => {
                get_factory(clap_sys::factory::plugin_factory::CLAP_PLUGIN_FACTORY_ID.as_ptr())
            }
            None => {
                if let Some(deinit) = entry.deinit {
                    deinit();
                }
                libc::dlclose(lib);
                return None;
            }
        };

        if factory_ptr.is_null() {
            if let Some(deinit) = entry.deinit {
                deinit();
            }
            libc::dlclose(lib);
            return None;
        }

        let factory = &*(factory_ptr
            as *const clap_sys::factory::plugin_factory::clap_plugin_factory);

        Some(factory)
    }
}
