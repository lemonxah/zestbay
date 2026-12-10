use super::*;

const MAX_ATOM_MESSAGES_PER_TICK: usize = 64;

pub(super) struct UiTimerData {
    pub(super) target: UiTarget,
    pub(super) port_updates: crate::lv2::types::SharedPortUpdates,
    atom_event_transfer_urid: u32,
    idle_iface: Option<&'static Lv2UiIdleInterface>,
    ui_handle: *mut c_void,
    pub(super) closing: Arc<AtomicBool>,
    instance_id: u64,
    pub(super) timer_removed: AtomicBool,
    prev_control_outputs: Vec<f32>,
    prev_control_inputs: Vec<f32>,
}

fn forward_sequence_events(td: &UiTimerData, port_index: usize, data: &[u8]) {
    if data.len() < 16 {
        return;
    }
    let seq_body_size = u32::from_ne_bytes([data[0], data[1], data[2], data[3]]) as usize;
    let events_end = (8 + seq_body_size).min(data.len());
    let mut offset = 16usize;

    while offset + 16 <= events_end {
        let event_atom_offset = offset + 8;
        let ev_size = u32::from_ne_bytes([
            data[event_atom_offset],
            data[event_atom_offset + 1],
            data[event_atom_offset + 2],
            data[event_atom_offset + 3],
        ]) as usize;
        let atom_total = 8 + ev_size;
        if event_atom_offset + atom_total > events_end {
            break;
        }

        unsafe {
            td.target.port_event(
                port_index as c_uint,
                atom_total as c_uint,
                td.atom_event_transfer_urid as c_uint,
                data[event_atom_offset..].as_ptr() as *const c_void,
            );
        }

        let padded_size = (atom_total + 7) & !7;
        offset += 8 + padded_size;
    }
}

fn forward_control_changes(td: &mut UiTimerData) {
    let target = td.target;
    let send_port_event = |port_index: usize, value: f32| unsafe {
        target.port_event(
            port_index as c_uint,
            std::mem::size_of::<f32>() as c_uint,
            0,
            &value as *const f32 as *const c_void,
        );
    };

    for (i, slot) in td.port_updates.control_outputs.iter().enumerate() {
        let val = slot.value.load();
        let prev = td.prev_control_outputs.get(i).copied().unwrap_or(f32::NAN);
        if val.to_bits() != prev.to_bits() {
            if i < td.prev_control_outputs.len() {
                td.prev_control_outputs[i] = val;
            }
            send_port_event(slot.port_index, val);
        }
    }

    for (i, slot) in td.port_updates.control_inputs.iter().enumerate() {
        let val = slot.value.load();
        let prev = td.prev_control_inputs.get(i).copied().unwrap_or(f32::NAN);
        if val.to_bits() != prev.to_bits() {
            if i < td.prev_control_inputs.len() {
                td.prev_control_inputs[i] = val;
            }
            send_port_event(slot.port_index, val);
        }
    }
}

fn forward_atom_outputs(td: &UiTimerData) {
    if td.atom_event_transfer_urid != 0 {
        for atom_buf in td.port_updates.atom_outputs.iter() {
            for _ in 0..MAX_ATOM_MESSAGES_PER_TICK {
                let Some(data) = atom_buf.read() else {
                    break;
                };
                forward_sequence_events(td, atom_buf.port_index, &data);
            }
        }
    }
}

pub(super) unsafe extern "C" fn ui_timer_callback(data: *mut c_void) -> c_int {
    if data.is_null() {
        return 0;
    }
    let td = unsafe { &mut *(data as *mut UiTimerData) };
    if td.closing.load(Ordering::Acquire) || td.target.is_none() {
        td.timer_removed.store(true, Ordering::Release);
        return 0;
    }

    forward_control_changes(td);

    forward_atom_outputs(td);

    if let Some(idle_iface) = td.idle_iface
        && let Some(idle_fn) = idle_iface.idle
    {
        let result = unsafe { idle_fn(td.ui_handle) };
        if result != 0 {
            td.timer_removed.store(true, Ordering::Release);
            let instance_id = td.instance_id;
            let close_data = Box::into_raw(Box::new(instance_id));
            unsafe {
                g_idle_add(Some(close_window_idle_callback), close_data as *mut c_void);
            }
            return 0;
        }
    }

    if let UiTarget::External { widget, .. } = td.target
        && let Some(run) = unsafe { (*widget).run }
    {
        unsafe { run(widget) };
    }

    1
}

pub(super) fn start_ui_timer(
    req: &OpenUiRequest,
    opened: &OpenedUi,
    closing_flag: Arc<AtomicBool>,
) -> (*mut UiTimerData, c_uint) {
    let instance_id = req.instance_id;

    let atom_event_transfer_urid = req
        .urid_mapper
        .map("http://lv2plug.in/ns/ext/atom#eventTransfer");
    let n_control_outputs = req.port_updates.control_outputs.len();
    let n_control_inputs = req.port_updates.control_inputs.len();
    let timer_data = Box::into_raw(Box::new(UiTimerData {
        target: opened.target,
        port_updates: req.port_updates.clone(),
        atom_event_transfer_urid,
        idle_iface: opened.idle_iface,
        ui_handle: opened.ui_handle,
        closing: closing_flag,
        instance_id,
        timer_removed: AtomicBool::new(false),
        prev_control_outputs: vec![f32::NAN; n_control_outputs],
        prev_control_inputs: vec![f32::NAN; n_control_inputs],
    }));
    let timer_source_id =
        unsafe { g_timeout_add(33, Some(ui_timer_callback), timer_data as *mut c_void) };

    (timer_data, timer_source_id)
}
