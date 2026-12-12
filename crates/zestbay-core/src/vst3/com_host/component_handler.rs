use super::*;

#[repr(C)]
pub struct HostComponentHandler {
    vtbl: *const IComponentHandlerVtbl,
    ref_count: AtomicU32,
    pub instance_id: PluginInstanceId,
    pub shared: Arc<Vst3SharedParams>,
}

unsafe impl Send for HostComponentHandler {}
unsafe impl Sync for HostComponentHandler {}

static HOST_COMPONENT_HANDLER_VTBL: IComponentHandlerVtbl = IComponentHandlerVtbl {
    base: FUnknownVtbl {
        queryInterface: host_ch_query_interface,
        addRef: host_ch_add_ref,
        release: host_ch_release,
    },
    beginEdit: host_ch_begin_edit,
    performEdit: host_ch_perform_edit,
    endEdit: host_ch_end_edit,
    restartComponent: host_ch_restart_component,
};

unsafe extern "system" fn host_ch_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IComponentHandler_iid {
            host_ch_add_ref(this);
            *obj = this as *mut c_void;
            return kResultOk;
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

unsafe extern "system" fn host_ch_add_ref(this: *mut FUnknown) -> uint32 {
    unsafe {
        let ch = this as *mut HostComponentHandler;
        let old = (*ch).ref_count.fetch_add(1, Ordering::Relaxed);
        old + 1
    }
}

unsafe extern "system" fn host_ch_release(this: *mut FUnknown) -> uint32 {
    unsafe {
        let ch = this as *mut HostComponentHandler;
        let old = (*ch).ref_count.fetch_sub(1, Ordering::Release);
        if old == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(ch));
            return 0;
        }
        old - 1
    }
}

unsafe extern "system" fn host_ch_begin_edit(
    _this: *mut IComponentHandler,
    _id: ParamID,
) -> tresult {
    kResultOk
}

unsafe extern "system" fn host_ch_perform_edit(
    this: *mut IComponentHandler,
    id: ParamID,
    value_normalized: ParamValue,
) -> tresult {
    unsafe {
        let shared = &(*(this as *mut HostComponentHandler)).shared;
        if let Some(idx) = shared.index_of(id)
            && let Some(slot) = shared.port_updates.control_inputs.get(idx)
        {
            let v = value_normalized.clamp(0.0, 1.0) as f32;
            shared.controller_bits[idx].store(v.to_bits(), Ordering::Relaxed);
            slot.value.store(v);
        }
        kResultOk
    }
}

unsafe extern "system" fn host_ch_end_edit(_this: *mut IComponentHandler, _id: ParamID) -> tresult {
    kResultOk
}

unsafe extern "system" fn host_ch_restart_component(
    this: *mut IComponentHandler,
    flags: int32,
) -> tresult {
    if !crate::clap::threading::is_audio_thread() {
        log::debug!(
            "VST3 IComponentHandler::restartComponent(flags=0x{:x})",
            flags
        );
    }
    unsafe {
        let shared = &(*(this as *mut HostComponentHandler)).shared;
        shared.restart_flags.fetch_or(flags, Ordering::AcqRel);
    }
    kResultOk
}

pub fn new_host_component_handler(
    instance_id: PluginInstanceId,
    shared: Arc<Vst3SharedParams>,
) -> *mut HostComponentHandler {
    let ch = Box::new(HostComponentHandler {
        vtbl: &HOST_COMPONENT_HANDLER_VTBL,
        ref_count: AtomicU32::new(1),
        instance_id,
        shared,
    });
    Box::into_raw(ch)
}

/// # Safety
/// `ch` must be null or a component handler this side still holds a reference to; it must not be used after this call.
pub unsafe fn release_host_component_handler(ch: *mut HostComponentHandler) {
    if !ch.is_null() {
        unsafe {
            host_ch_release(ch as *mut FUnknown);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn component_handler_perform_edit() {
        unsafe {
            let port_updates = Arc::new(PortUpdates {
                control_inputs: vec![
                    PortSlot { port_index: 0, value: AtomicF32::new(0.0) },
                    PortSlot { port_index: 1, value: AtomicF32::new(0.5) },
                ],
                control_outputs: Vec::new(),
                atom_outputs: Vec::new(),
                atom_inputs: Vec::new(),
            });

            let shared = Arc::new(Vst3SharedParams::new(port_updates.clone(), vec![200, 100]));
            let ch = new_host_component_handler(42, shared.clone());

            let r = host_ch_perform_edit(ch as *mut IComponentHandler, 100, 0.75);
            assert_eq!(r, kResultOk);
            assert!((port_updates.control_inputs[1].value.load() - 0.75).abs() < 1e-5);
            assert_eq!(
                shared.controller_bits[1].load(Ordering::Relaxed),
                0.75f32.to_bits()
            );

            let r = host_ch_perform_edit(ch as *mut IComponentHandler, 200, 0.25);
            assert_eq!(r, kResultOk);
            assert!((port_updates.control_inputs[0].value.load() - 0.25).abs() < 1e-5);

            let r = host_ch_perform_edit(ch as *mut IComponentHandler, 999, 0.5);
            assert_eq!(r, kResultOk);

            release_host_component_handler(ch);
        }
    }

    #[test]
    fn component_handler_begin_end_edit_are_noop() {
        unsafe {
            let port_updates = Arc::new(PortUpdates {
                control_inputs: Vec::new(),
                control_outputs: Vec::new(),
                atom_outputs: Vec::new(),
                atom_inputs: Vec::new(),
            });
            let shared = Arc::new(Vst3SharedParams::new(port_updates, Vec::new()));
            let ch = new_host_component_handler(1, shared);

            assert_eq!(host_ch_begin_edit(ch as *mut IComponentHandler, 0), kResultOk);
            assert_eq!(host_ch_end_edit(ch as *mut IComponentHandler, 0), kResultOk);

            release_host_component_handler(ch);
        }
    }

    #[test]
    fn component_handler_restart_flags_accumulate() {
        unsafe {
            let port_updates = Arc::new(PortUpdates {
                control_inputs: Vec::new(),
                control_outputs: Vec::new(),
                atom_outputs: Vec::new(),
                atom_inputs: Vec::new(),
            });
            let shared = Arc::new(Vst3SharedParams::new(port_updates, Vec::new()));
            let ch = new_host_component_handler(1, shared.clone());
            let ich = ch as *mut IComponentHandler;
            assert_eq!(host_ch_restart_component(ich, RestartFlags_::kParamValuesChanged), kResultOk);
            assert_eq!(host_ch_restart_component(ich, RestartFlags_::kIoChanged), kResultOk);
            assert_eq!(
                shared.restart_flags.swap(0, Ordering::AcqRel),
                RestartFlags_::kParamValuesChanged | RestartFlags_::kIoChanged
            );
            release_host_component_handler(ch);
        }
    }
}
