use super::*;

#[cfg(test)]
const MAX_PARAM_CHANGES: usize = 128;

#[repr(C)]
pub(super) struct InlineParamValueQueue {
    vtbl: *const IParamValueQueueVtbl,
    pub(super) param_id: ParamID,
    pub(super) value: ParamValue,
    pub(super) offset: i32,
    used: bool,
}

static INLINE_PVQ_VTBL: IParamValueQueueVtbl = IParamValueQueueVtbl {
    base: FUnknownVtbl {
        queryInterface: ipvq_query_interface,
        addRef: ipvq_add_ref,
        release: ipvq_release,
    },
    getParameterId: ipvq_get_parameter_id,
    getPointCount: ipvq_get_point_count,
    getPoint: ipvq_get_point,
    addPoint: ipvq_add_point,
};

pub(super) unsafe extern "system" fn ipvq_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut std::ffi::c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IParamValueQueue_iid {
            *obj = this as *mut std::ffi::c_void;
            return kResultOk;
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

pub(super) unsafe extern "system" fn ipvq_add_ref(_this: *mut FUnknown) -> uint32 {
    1
}

pub(super) unsafe extern "system" fn ipvq_release(_this: *mut FUnknown) -> uint32 {
    1
}

unsafe extern "system" fn ipvq_get_parameter_id(this: *mut IParamValueQueue) -> ParamID {
    unsafe {
        let q = this as *mut InlineParamValueQueue;
        (*q).param_id
    }
}

unsafe extern "system" fn ipvq_get_point_count(this: *mut IParamValueQueue) -> int32 {
    unsafe {
        let q = this as *mut InlineParamValueQueue;
        if (*q).used { 1 } else { 0 }
    }
}

pub(super) unsafe extern "system" fn ipvq_get_point(
    this: *mut IParamValueQueue,
    index: int32,
    sample_offset: *mut int32,
    value: *mut ParamValue,
) -> tresult {
    unsafe {
        let q = this as *mut InlineParamValueQueue;
        if index != 0 || !(*q).used {
            return kInvalidArgument;
        }
        if !sample_offset.is_null() {
            *sample_offset = (*q).offset;
        }
        if !value.is_null() {
            *value = (*q).value;
        }
        kResultOk
    }
}

unsafe extern "system" fn ipvq_add_point(
    _this: *mut IParamValueQueue,
    _sample_offset: int32,
    _value: ParamValue,
    _index: *mut int32,
) -> tresult {
    kResultFalse
}

#[repr(C)]
pub(super) struct InlineParameterChanges {
    vtbl: *const IParameterChangesVtbl,
    pub(super) queues: Vec<InlineParamValueQueue>,
    pub(super) used_count: i32,
}

static INLINE_PC_VTBL: IParameterChangesVtbl = IParameterChangesVtbl {
    base: FUnknownVtbl {
        queryInterface: ipc_query_interface,
        addRef: ipc_add_ref,
        release: ipc_release,
    },
    getParameterCount: ipc_get_parameter_count,
    getParameterData: ipc_get_parameter_data,
    addParameterData: ipc_add_parameter_data,
};

pub(super) unsafe extern "system" fn ipc_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut std::ffi::c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IParameterChanges_iid {
            *obj = this as *mut std::ffi::c_void;
            return kResultOk;
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

pub(super) unsafe extern "system" fn ipc_add_ref(_this: *mut FUnknown) -> uint32 {
    1
}

pub(super) unsafe extern "system" fn ipc_release(_this: *mut FUnknown) -> uint32 {
    1
}

unsafe extern "system" fn ipc_get_parameter_count(this: *mut IParameterChanges) -> int32 {
    unsafe {
        let pc = this as *mut InlineParameterChanges;
        (*pc).used_count
    }
}

unsafe extern "system" fn ipc_get_parameter_data(
    this: *mut IParameterChanges,
    index: int32,
) -> *mut IParamValueQueue {
    unsafe {
        let pc = this as *mut InlineParameterChanges;
        if index < 0 || index >= (*pc).used_count {
            return std::ptr::null_mut();
        }
        let queues_ptr = (*pc).queues.as_mut_ptr();
        queues_ptr.add(index as usize) as *mut IParamValueQueue
    }
}

unsafe extern "system" fn ipc_add_parameter_data(
    _this: *mut IParameterChanges,
    _id: *const ParamID,
    _index: *mut int32,
) -> *mut IParamValueQueue {
    std::ptr::null_mut()
}

impl InlineParameterChanges {
    #[cfg(test)]
    fn new() -> Self {
        Self::with_capacity(MAX_PARAM_CHANGES)
    }

    pub(super) fn with_capacity(n: usize) -> Self {
        let mut queues = Vec::with_capacity(n);
        for _ in 0..n {
            queues.push(InlineParamValueQueue {
                vtbl: &INLINE_PVQ_VTBL,
                param_id: 0,
                value: 0.0,
                offset: 0,
                used: false,
            });
        }
        Self {
            vtbl: &INLINE_PC_VTBL,
            queues,
            used_count: 0,
        }
    }

    #[inline]
    pub(super) fn reset(&mut self) {
        for q in self.queues.iter_mut().take(self.used_count as usize) {
            q.used = false;
        }
        self.used_count = 0;
    }

    #[inline]
    pub(super) fn add_change(&mut self, param_id: ParamID, value: ParamValue) -> bool {
        self.add_change_at(param_id, value, 0).is_some()
    }

    #[inline]
    pub(super) fn add_change_at(&mut self, param_id: ParamID, value: ParamValue, offset: i32) -> Option<usize> {
        let idx = self.used_count as usize;
        let queue = self.queues.get_mut(idx)?;
        queue.param_id = param_id;
        queue.value = value;
        queue.offset = offset;
        queue.used = true;
        self.used_count += 1;
        Some(idx)
    }

    #[inline]
    pub(super) fn update_change(&mut self, idx: usize, value: ParamValue, offset: i32) {
        if let Some(queue) = self.queues.get_mut(idx) {
            queue.value = value;
            queue.offset = offset;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn param_changes_new_is_empty() {
        let pc = InlineParameterChanges::new();
        assert_eq!(pc.used_count, 0);
        assert_eq!(pc.queues.len(), MAX_PARAM_CHANGES);
    }

    #[test]
    fn param_changes_add_and_count() {
        let mut pc = InlineParameterChanges::new();

        assert!(pc.add_change(100, 0.5));
        assert_eq!(pc.used_count, 1);
        assert_eq!(pc.queues[0].param_id, 100);
        assert!((pc.queues[0].value - 0.5).abs() < 1e-9);
        assert!(pc.queues[0].used);

        assert!(pc.add_change(200, 0.75));
        assert_eq!(pc.used_count, 2);
        assert_eq!(pc.queues[1].param_id, 200);
    }

    #[test]
    fn param_changes_reset_clears() {
        let mut pc = InlineParameterChanges::new();
        pc.add_change(100, 0.5);
        pc.add_change(200, 0.75);
        assert_eq!(pc.used_count, 2);

        pc.reset();
        assert_eq!(pc.used_count, 0);
        assert!(!pc.queues[0].used);
        assert!(!pc.queues[1].used);
    }

    #[test]
    fn param_changes_full_returns_false() {
        let mut pc = InlineParameterChanges::new();
        for i in 0..MAX_PARAM_CHANGES {
            assert!(pc.add_change(i as u32, 0.0));
        }
        assert_eq!(pc.used_count, MAX_PARAM_CHANGES as i32);
        assert!(!pc.add_change(999, 0.0));
        assert_eq!(pc.used_count, MAX_PARAM_CHANGES as i32);
    }

    #[test]
    fn param_changes_reset_then_reuse() {
        let mut pc = InlineParameterChanges::new();
        pc.add_change(1, 0.1);
        pc.add_change(2, 0.2);
        pc.reset();

        pc.add_change(3, 0.3);
        assert_eq!(pc.used_count, 1);
        assert_eq!(pc.queues[0].param_id, 3);
        assert!((pc.queues[0].value - 0.3).abs() < 1e-9);
    }

    #[test]
    fn input_changes_with_capacity() {
        let mut pc = InlineParameterChanges::with_capacity(2);
        assert!(pc.add_change(1, 0.1));
        assert!(pc.add_change(2, 0.2));
        assert!(!pc.add_change(3, 0.3));
    }
}
