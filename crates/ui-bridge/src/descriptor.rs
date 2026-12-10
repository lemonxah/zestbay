use super::*;

pub(super) unsafe fn load_ui_descriptor(
    binary: &CStr,
    ui_uri: &CStr,
) -> Result<(*mut c_void, *const LV2UI_Descriptor), String> {
    unsafe {
        let lib = libc::dlopen(binary.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if lib.is_null() {
            return Err(format!("dlopen failed: {:?}", binary));
        }

        let desc_sym = libc::dlsym(lib, c"lv2ui_descriptor".as_ptr());
        if desc_sym.is_null() {
            libc::dlclose(lib);
            return Err("No lv2ui_descriptor symbol".into());
        }

        let lv2ui_descriptor_fn: unsafe extern "C" fn(c_uint) -> *const LV2UI_Descriptor =
            std::mem::transmute(desc_sym);

        for idx in 0..100u32 {
            let desc = lv2ui_descriptor_fn(idx);
            if desc.is_null() {
                break;
            }
            if !(*desc).uri.is_null() && CStr::from_ptr((*desc).uri) == ui_uri {
                return Ok((lib, desc));
            }
        }
        libc::dlclose(lib);
        Err("UI descriptor not found".into())
    }
}

pub(super) unsafe fn instantiate_ui(
    instantiate_fn: InstantiateUi,
    descriptor: *const LV2UI_Descriptor,
    names: &UiNames,
    controller_ptr: *mut c_void,
    features: *const *const LV2Feature,
) -> (*mut c_void, *mut c_void) {
    unsafe {
        let mut widget: *mut c_void = ptr::null_mut();
        let ui_handle = instantiate_fn(
            descriptor,
            names.plugin_uri.as_ptr(),
            names.bundle.as_ptr(),
            port_write_callback,
            controller_ptr,
            &mut widget,
            features,
        );
        (ui_handle, widget)
    }
}

pub(super) unsafe fn send_control_values(
    descriptor: *const LV2UI_Descriptor,
    ui_handle: *mut c_void,
    control_values: &[(usize, f32)],
) {
    unsafe {
        if let Some(port_event_fn) = (*descriptor).port_event {
            for &(port_index, value) in control_values {
                port_event_fn(
                    ui_handle, port_index as c_uint,
                    std::mem::size_of::<f32>() as c_uint,
                    0, &value as *const f32 as *const c_void,
                );
            }
        }
    }
}
