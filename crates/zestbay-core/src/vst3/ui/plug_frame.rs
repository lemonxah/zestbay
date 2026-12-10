use super::*;

#[repr(C)]
pub(super) struct HostPlugFrame {
    vtbl: *const IPlugFrameVtbl,
    ref_count: std::sync::atomic::AtomicU32,
    instance_id: PluginInstanceId,
    run_loop: *mut HostRunLoop,
}

static HOST_PLUG_FRAME_VTBL: IPlugFrameVtbl = IPlugFrameVtbl {
    base: FUnknownVtbl {
        queryInterface: host_plug_frame_query_interface,
        addRef: host_plug_frame_add_ref,
        release: host_plug_frame_release,
    },
    resizeView: host_plug_frame_resize_view,
};

unsafe extern "system" fn host_plug_frame_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IPlugFrame_iid {
            host_plug_frame_add_ref(this);
            *obj = this as *mut c_void;
            return kResultOk;
        }
        if *iid_ref == IRunLoop_iid {
            let frame = this as *mut HostPlugFrame;
            if !(*frame).run_loop.is_null() {
                crate::vst3::com_host::host_run_loop_add_ref((*frame).run_loop as *mut FUnknown);
                *obj = (*frame).run_loop as *mut c_void;
                return kResultOk;
            }
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

unsafe extern "system" fn host_plug_frame_add_ref(this: *mut FUnknown) -> uint32 {
    unsafe {
        let frame = this as *mut HostPlugFrame;
        let old = (*frame).ref_count.fetch_add(1, Ordering::Relaxed);
        old + 1
    }
}

pub(super) unsafe extern "system" fn host_plug_frame_release(this: *mut FUnknown) -> uint32 {
    unsafe {
        let frame = this as *mut HostPlugFrame;
        let old = (*frame).ref_count.fetch_sub(1, Ordering::AcqRel);
        if old == 1 {
            let frame = Box::from_raw(frame);
            if !frame.run_loop.is_null() {
                crate::vst3::com_host::host_run_loop_release(frame.run_loop as *mut FUnknown);
            }
            return 0;
        }
        old - 1
    }
}

unsafe extern "system" fn host_plug_frame_resize_view(
    this: *mut IPlugFrame,
    view: *mut IPlugView,
    new_size: *mut ViewRect,
) -> tresult {
    unsafe {
        if new_size.is_null() {
            return kInvalidArgument;
        }
        let frame = this as *mut HostPlugFrame;
        let instance_id = (*frame).instance_id;
        let rect = *new_size;
        let w = (rect.right - rect.left).max(1) as u32;
        let h = (rect.bottom - rect.top).max(1) as u32;

        log::debug!(
            "VST3 IPlugFrame::resizeView {}x{} (instance {})",
            w,
            h,
            instance_id
        );

        if !threading::is_main_thread() {
            let known = with_guis(|m| match m.get_mut(&instance_id) {
                Some(s) => {
                    s.pending_size = Some(rect);
                    true
                }
                None => false,
            });
            return if known { kResultOk } else { kResultFalse };
        }

        let known = with_guis(|m| match m.get(&instance_id) {
            Some(s) => {
                s.window.resize(w, h);
                true
            }
            None => false,
        });
        if !known {
            return kResultFalse;
        }
        if !view.is_null() {
            let mut r = rect;
            ((*(*view).vtbl).onSize)(view, &mut r);
        }
        kResultOk
    }
}

pub(super) fn new_host_plug_frame(instance_id: PluginInstanceId, run_loop: *mut HostRunLoop) -> *mut HostPlugFrame {
    if !run_loop.is_null() {
        unsafe {
            crate::vst3::com_host::host_run_loop_add_ref(run_loop as *mut FUnknown);
        }
    }
    let frame = Box::new(HostPlugFrame {
        vtbl: &HOST_PLUG_FRAME_VTBL,
        ref_count: std::sync::atomic::AtomicU32::new(1),
        instance_id,
        run_loop,
    });
    Box::into_raw(frame)
}
