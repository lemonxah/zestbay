use super::*;

#[derive(Clone, Copy)]
pub(super) enum UiTarget {
    None,
    Window {
        descriptor: *const Lv2UiDescriptor,
        handle: *mut c_void,
    },
    External {
        descriptor: *const Lv2UiDescriptor,
        handle: *mut c_void,
        widget: *mut ExternalUiWidget,
    },
}

impl UiTarget {
    pub(super) fn is_none(&self) -> bool {
        matches!(self, UiTarget::None)
    }

    pub(super) unsafe fn port_event(&self, port_index: c_uint, size: c_uint, format: c_uint, buffer: *const c_void) {
        unsafe {
            match *self {
                UiTarget::None => {}
                UiTarget::Window { descriptor, handle }
                | UiTarget::External {
                    descriptor, handle, ..
                } => {
                    if let Some(port_event) = (*descriptor).port_event {
                        port_event(handle, port_index, size, format, buffer);
                    }
                }
            }
        }
    }
}

pub(super) unsafe fn send_control_values(target: UiTarget, values: &[(usize, f32)]) {
    for &(port_index, value) in values {
        unsafe {
            target.port_event(
                port_index as c_uint,
                std::mem::size_of::<f32>() as c_uint,
                0,
                &value as *const f32 as *const c_void,
            );
        }
    }
}
