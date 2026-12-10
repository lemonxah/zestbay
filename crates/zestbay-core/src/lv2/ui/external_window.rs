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
    log::error!("External UI for instance {}: {}", req.instance_id, message);
    send_ui_error(req, message);
}

fn fail<T>(req: &OpenUiRequest, message: String) -> Result<T, OpenFailure> {
    report(req, message);
    Err(OpenFailure::Failed)
}

fn crashed<T>(req: &OpenUiRequest, message: String) -> Result<T, OpenFailure> {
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

unsafe fn instantiate_external_ui(
    req: &OpenUiRequest,
    names: &UiCStrings,
    lib: *mut c_void,
    descriptor: *const Lv2UiDescriptor,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<(*mut c_void, *mut ExternalUiWidget), OpenFailure> {
    unsafe {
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
        let widget = widget as *mut ExternalUiWidget;
        if widget.is_null() {
            if let Some(cleanup) = (*descriptor).cleanup {
                cleanup(handle);
            }
            return fail(req, "The plugin UI did not give a window to show".into());
        }

        Ok((handle, widget))
    }
}

pub(super) unsafe fn show_external_ui(req: &OpenUiRequest, widget: *mut ExternalUiWidget) -> Result<(), OpenFailure> {
    unsafe {
        if let Some(show) = (*widget).show {
            arm_crash_guard();
            if sigsetjmp(&raw mut CRASH_JUMP_BUF, 1) == 0 {
                show(widget);
            }
            disarm_crash_guard();
            if CRASH_CAUGHT.load(Ordering::SeqCst) {
                return crashed(req, "The plugin UI crashed while showing its window".into());
            }
        }
        Ok(())
    }
}

pub(super) unsafe fn open_external_ui(
    req: &OpenUiRequest,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<OpenedUi, OpenFailure> {
    let instance_id = req.instance_id;

    unsafe {
        let (lib, descriptor) = load_ui_descriptor(req, names)?;
        let (handle, widget) =
            instantiate_external_ui(req, names, lib, descriptor, controller_ptr, features)?;

        let target = UiTarget::External {
            descriptor,
            handle,
            widget,
        };
        send_control_values(target, &req.control_values);

        show_external_ui(req, widget)?;
        log::info!("External plugin UI shown for instance {}", instance_id);

        Ok(OpenedUi {
            kind: WindowKind::External {
                descriptor,
                handle,
                widget,
            },
            target,
            idle_iface: None,
            ui_handle: handle,
        })
    }
}
