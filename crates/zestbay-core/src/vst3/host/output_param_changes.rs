use super::*;

#[repr(C)]
pub(super) struct OutputParamQueue {
    vtbl: *const IParamValueQueueVtbl,
    param_id: ParamID,
    pub(super) value: ParamValue,
    pub(super) points: i32,
    slot: i32,
}

static OUTPUT_PVQ_VTBL: IParamValueQueueVtbl = IParamValueQueueVtbl {
    base: FUnknownVtbl {
        queryInterface: ipvq_query_interface,
        addRef: ipvq_add_ref,
        release: ipvq_release,
    },
    getParameterId: opvq_get_parameter_id,
    getPointCount: opvq_get_point_count,
    getPoint: opvq_get_point,
    addPoint: opvq_add_point,
};

unsafe extern "system" fn opvq_get_parameter_id(this: *mut IParamValueQueue) -> ParamID {
    unsafe { (*(this as *mut OutputParamQueue)).param_id }
}

unsafe extern "system" fn opvq_get_point_count(this: *mut IParamValueQueue) -> int32 {
    unsafe { (*(this as *mut OutputParamQueue)).points }
}

unsafe extern "system" fn opvq_get_point(
    this: *mut IParamValueQueue,
    index: int32,
    sample_offset: *mut int32,
    value: *mut ParamValue,
) -> tresult {
    unsafe {
        let q = &*(this as *mut OutputParamQueue);
        if index < 0 || index >= q.points {
            return kInvalidArgument;
        }
        if !sample_offset.is_null() {
            *sample_offset = 0;
        }
        if !value.is_null() {
            *value = q.value;
        }
        kResultOk
    }
}

unsafe extern "system" fn opvq_add_point(
    this: *mut IParamValueQueue,
    _sample_offset: int32,
    value: ParamValue,
    index: *mut int32,
) -> tresult {
    unsafe {
        let q = &mut *(this as *mut OutputParamQueue);
        q.value = value;
        if !index.is_null() {
            *index = q.points;
        }
        q.points = q.points.saturating_add(1);
        kResultOk
    }
}

#[repr(C)]
pub(super) struct OutputParameterChanges {
    vtbl: *const IParameterChangesVtbl,
    pub(super) queues: Vec<OutputParamQueue>,
    pub(super) touched: Vec<usize>,
    id_index: Vec<(ParamID, usize)>,
}

static OUTPUT_PC_VTBL: IParameterChangesVtbl = IParameterChangesVtbl {
    base: FUnknownVtbl {
        queryInterface: ipc_query_interface,
        addRef: ipc_add_ref,
        release: ipc_release,
    },
    getParameterCount: opc_get_parameter_count,
    getParameterData: opc_get_parameter_data,
    addParameterData: opc_add_parameter_data,
};

unsafe extern "system" fn opc_get_parameter_count(this: *mut IParameterChanges) -> int32 {
    unsafe { (*(this as *mut OutputParameterChanges)).touched.len() as int32 }
}

unsafe extern "system" fn opc_get_parameter_data(
    this: *mut IParameterChanges,
    index: int32,
) -> *mut IParamValueQueue {
    unsafe {
        let pc = &mut *(this as *mut OutputParameterChanges);
        match usize::try_from(index).ok().and_then(|i| pc.touched.get(i).copied()) {
            Some(q) => &mut pc.queues[q] as *mut OutputParamQueue as *mut IParamValueQueue,
            None => std::ptr::null_mut(),
        }
    }
}

unsafe extern "system" fn opc_add_parameter_data(
    this: *mut IParameterChanges,
    id: *const ParamID,
    index: *mut int32,
) -> *mut IParamValueQueue {
    unsafe {
        if id.is_null() {
            return std::ptr::null_mut();
        }
        let pc = &mut *(this as *mut OutputParameterChanges);
        match pc.queue_for(*id) {
            Some((q, slot)) => {
                if !index.is_null() {
                    *index = slot;
                }
                &mut pc.queues[q] as *mut OutputParamQueue as *mut IParamValueQueue
            }
            None => std::ptr::null_mut(),
        }
    }
}

impl OutputParameterChanges {
    pub(super) fn new(ids: &[ParamID]) -> Self {
        let mut queues = Vec::with_capacity(ids.len() + 1);
        for &id in ids.iter().chain(std::iter::once(&0)) {
            queues.push(OutputParamQueue {
                vtbl: &OUTPUT_PVQ_VTBL,
                param_id: id,
                value: 0.0,
                points: 0,
                slot: -1,
            });
        }
        let mut id_index: Vec<(ParamID, usize)> =
            ids.iter().enumerate().map(|(i, &id)| (id, i)).collect();
        id_index.sort_unstable_by_key(|&(id, _)| id);
        Self {
            vtbl: &OUTPUT_PC_VTBL,
            touched: Vec::with_capacity(queues.len()),
            queues,
            id_index,
        }
    }

    fn sink(&self) -> usize {
        self.queues.len() - 1
    }

    fn queue_for(&mut self, id: ParamID) -> Option<(usize, i32)> {
        let q = match self.id_index.binary_search_by_key(&id, |&(pid, _)| pid) {
            Ok(pos) => self.id_index[pos].1,
            Err(_) => self.sink(),
        };
        if q == self.sink() {
            self.queues[q].param_id = id;
        }
        if self.queues[q].slot < 0 {
            if self.touched.len() == self.touched.capacity() {
                return None;
            }
            self.queues[q].slot = self.touched.len() as i32;
            self.touched.push(q);
        }
        Some((q, self.queues[q].slot))
    }

    #[inline]
    pub(super) fn reset(&mut self) {
        for &q in &self.touched {
            self.queues[q].points = 0;
            self.queues[q].slot = -1;
        }
        self.touched.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn output_changes_capture_last_point_per_param() {
        unsafe {
            let mut out = OutputParameterChanges::new(&[30, 10, 20]);
            let pc = &mut out as *mut OutputParameterChanges as *mut IParameterChanges;
            let cap = out.touched.capacity();

            let mut index = -1;
            let q = opc_add_parameter_data(pc, &10, &mut index);
            assert!(!q.is_null());
            assert_eq!(index, 0);
            let mut pidx = -1;
            assert_eq!(opvq_add_point(q, 0, 0.25, &mut pidx), kResultOk);
            assert_eq!(opvq_add_point(q, 16, 0.75, &mut pidx), kResultOk);
            assert_eq!(pidx, 1);

            let mut index2 = -1;
            assert_eq!(opc_add_parameter_data(pc, &10, &mut index2), q);
            assert_eq!(index2, 0);

            let mut index3 = -1;
            let sink = opc_add_parameter_data(pc, &999, &mut index3);
            assert!(!sink.is_null());
            assert_eq!(opvq_get_parameter_id(sink), 999);

            assert_eq!(opc_get_parameter_count(pc), 2);
            assert_eq!(out.touched[0], 1);
            assert_eq!(out.queues[1].value, 0.75);
            assert_eq!(out.queues[1].points, 2);
            assert_eq!(out.touched.capacity(), cap);

            out.reset();
            assert_eq!(opc_get_parameter_count(pc), 0);
            assert_eq!(out.queues[1].points, 0);
            assert_eq!(out.queues[1].slot, -1);
        }
    }
}
