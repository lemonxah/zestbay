use super::*;

fn dl_error() -> String {
    let err = unsafe { libc::dlerror() };
    if err.is_null() {
        "unknown error".into()
    } else {
        unsafe { CStr::from_ptr(err) }.to_string_lossy().into_owned()
    }
}

fn report(req: &OpenUiRequest, message: String) {
    log::error!("Plugin UI for instance {}: {}", req.instance_id, message);
    send_ui_error(req, message);
}

pub(super) fn fail<T>(req: &OpenUiRequest, message: String) -> Result<T, OpenFailure> {
    report(req, message);
    Err(OpenFailure::Failed)
}

pub(super) fn crashed<T>(req: &OpenUiRequest, message: String) -> Result<T, OpenFailure> {
    report(req, message);
    Err(OpenFailure::Crashed)
}

unsafe fn load_ui_descriptor(
    req: &OpenUiRequest,
    names: &UiCStrings,
) -> Result<(*mut c_void, *const Lv2UiDescriptor), OpenFailure> {
    unsafe {
        let lib = libc::dlopen(names.binary_path.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
        if lib.is_null() {
            return fail(req, format!("Cannot load the plugin UI library: {}", dl_error()));
        }
        let sym = libc::dlsym(lib, c"lv2ui_descriptor".as_ptr());
        if sym.is_null() {
            libc::dlclose(lib);
            return fail(req, "The plugin UI library has no lv2ui_descriptor".into());
        }
        let get_descriptor: unsafe extern "C" fn(u32) -> *const Lv2UiDescriptor =
            std::mem::transmute(sym);
        let mut descriptor: *const Lv2UiDescriptor = ptr::null();
        for index in 0u32.. {
            let d = get_descriptor(index);
            if d.is_null() {
                break;
            }
            if !(*d).uri.is_null() && CStr::from_ptr((*d).uri) == names.ui_uri.as_c_str() {
                descriptor = d;
                break;
            }
        }
        if descriptor.is_null() {
            libc::dlclose(lib);
            return fail(
                req,
                format!(
                    "The plugin UI library does not provide {}",
                    names.ui_uri.to_string_lossy()
                ),
            );
        }

        Ok((lib, descriptor))
    }
}

pub(super) struct UiInstance {
    pub(super) descriptor: *const Lv2UiDescriptor,
    pub(super) handle: *mut c_void,
    pub(super) widget: *mut c_void,
}

impl UiInstance {
    pub(super) unsafe fn cleanup(&self) {
        unsafe {
            if let Some(cleanup) = (*self.descriptor).cleanup {
                cleanup(self.handle);
            }
        }
    }

    pub(super) fn target(&self) -> UiTarget {
        UiTarget::Window {
            descriptor: self.descriptor,
            handle: self.handle,
        }
    }

    pub(super) unsafe fn idle_interface(&self) -> Option<&'static Lv2UiIdleInterface> {
        unsafe {
            let extension_data = (*self.descriptor).extension_data?;
            let ext = extension_data(LV2_UI_IDLE_INTERFACE.as_ptr());
            if ext.is_null() {
                None
            } else {
                log::info!("Plugin supports ui:idleInterface");
                Some(&*(ext as *const Lv2UiIdleInterface))
            }
        }
    }
}

pub(super) unsafe fn instantiate_ui(
    req: &OpenUiRequest,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<UiInstance, OpenFailure> {
    unsafe {
        let (lib, descriptor) = load_ui_descriptor(req, names)?;
        let Some(instantiate) = (*descriptor).instantiate else {
            libc::dlclose(lib);
            return fail(req, "The plugin UI cannot be instantiated".into());
        };

        let mut widget: *mut c_void = ptr::null_mut();
        arm_crash_guard();
        let handle = if sigsetjmp(&raw mut CRASH_JUMP_BUF, 1) == 0 {
            instantiate(
                descriptor,
                names.plugin_uri.as_ptr(),
                names.bundle_path.as_ptr(),
                Some(port_write_callback),
                controller_ptr,
                &mut widget,
                features.as_ptr(),
            )
        } else {
            ptr::null_mut()
        };
        disarm_crash_guard();
        if CRASH_CAUGHT.load(Ordering::SeqCst) {
            return crashed(req, "The plugin UI crashed while opening".into());
        }
        if handle.is_null() {
            return fail(req, "The plugin UI failed to open".into());
        }

        Ok(UiInstance {
            descriptor,
            handle,
            widget,
        })
    }
}
