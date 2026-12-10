use super::*;

pub(super) struct UiController {
    pub(super) instance_id: u64,
    pub(super) cmd_tx: Sender<PwCommand>,
    pub(super) symbol_to_index: Vec<(String, usize)>,
    pub(super) port_updates: Option<crate::lv2::types::SharedPortUpdates>,
    pub(super) closing: Arc<AtomicBool>,
    pub(super) ui_closed: AtomicBool,
}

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
        log::debug!(
            "UI port write: instance={}, index={}, value={}",
            ctrl.instance_id,
            port_index,
            value
        );
        let _ = ctrl.cmd_tx.send(PwCommand::SetPluginParameter {
            instance_id: ctrl.instance_id,
            port_index: port_index as usize,
            value,
        });
    } else if protocol != 0 && buffer_size > 0
        && let Some(ref port_updates) = ctrl.port_updates
    {
        let data =
            unsafe { std::slice::from_raw_parts(buffer as *const u8, buffer_size as usize) };
        for atom_in in port_updates.atom_inputs.iter() {
            if atom_in.port_index == port_index as usize {
                if !atom_in.write(data) {
                    log::warn!(
                        "UI atom queue full for instance {} port {}; message dropped",
                        ctrl.instance_id,
                        port_index
                    );
                }
                break;
            }
        }
    }
}

pub(super) unsafe extern "C" fn port_index_callback(
    controller: *mut c_void,
    port_symbol: *const c_char,
) -> c_uint {
    if controller.is_null() || port_symbol.is_null() {
        return u32::MAX;
    }
    let ctrl = unsafe { &*(controller as *const UiController) };
    let symbol = unsafe { CStr::from_ptr(port_symbol) };
    let symbol = match symbol.to_str() {
        Ok(s) => s,
        Err(_) => return u32::MAX,
    };
    for (sym, idx) in &ctrl.symbol_to_index {
        if sym == symbol {
            return *idx as c_uint;
        }
    }
    u32::MAX
}

pub(super) unsafe extern "C" fn external_ui_closed(controller: *mut c_void) {
    if controller.is_null() {
        return;
    }
    let ctrl = unsafe { &*(controller as *const UiController) };
    ctrl.ui_closed.store(true, Ordering::Release);
    if ctrl.closing.swap(true, Ordering::AcqRel) {
        return;
    }
    log::info!(
        "External plugin UI closed by the user for instance {}",
        ctrl.instance_id
    );
    send_gtk_command(GtkCommand::Close {
        instance_id: ctrl.instance_id,
        destroyed_by_gtk: false,
        ack: None,
    });
}
