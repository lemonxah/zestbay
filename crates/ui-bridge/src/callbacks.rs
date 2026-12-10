use super::*;

pub(super) unsafe extern "C" fn port_write_callback(
    controller: *mut c_void,
    port_index: c_uint,
    buffer_size: c_uint,
    protocol: c_uint,
    buffer: *const c_void,
) {
    if controller.is_null() || buffer.is_null() {
        return;
    }
    let ctrl = unsafe { &*(controller as *const UiController) };
    if protocol == 0 && buffer_size == 4 {
        let value = unsafe { *(buffer as *const f32) };
        send_message(&BridgeMessage::PortWrite {
            instance_id: ctrl.instance_id,
            port_index: port_index as usize,
            value,
        });
    } else if protocol != 0 && buffer_size > 0 {
        let data = unsafe { std::slice::from_raw_parts(buffer as *const u8, buffer_size as usize) };
        send_message(&BridgeMessage::AtomWrite {
            instance_id: ctrl.instance_id,
            port_index: port_index as usize,
            data_b64: base64_encode(data),
        });
    }
}

pub(super) unsafe extern "C" fn ui_resize_callback(
    handle: *mut c_void,
    width: c_int,
    height: c_int,
) -> c_int {
    unsafe {
        if !handle.is_null() && width > 0 && height > 0 {
            let win = handle as *mut PluginUiWindow;
            XResizeWindow((*win).display, (*win).host_window, width as c_uint, height as c_uint);
            if (*win).child_window != 0 {
                XResizeWindow((*win).display, (*win).child_window, width as c_uint, height as c_uint);
            }
            XFlush((*win).display);
        }
    }
    0
}

pub(super) unsafe extern "C" fn external_ui_closed(controller: *mut c_void) {
    if controller.is_null() {
        return;
    }
    let ctrl = unsafe { &*(controller as *const UiController) };
    ctrl.ui_closed.store(true, Ordering::Release);
}
