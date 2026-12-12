use super::*;

#[repr(C)]
pub struct MemoryStream {
    vtbl: *const IBStreamVtbl,
    ref_count: AtomicU32,
    pub data: Vec<u8>,
    pub pos: usize,
}

unsafe impl Send for MemoryStream {}

static MEMORY_STREAM_VTBL: IBStreamVtbl = IBStreamVtbl {
    base: FUnknownVtbl {
        queryInterface: ms_query_interface,
        addRef: ms_add_ref,
        release: ms_release,
    },
    read: ms_read,
    write: ms_write,
    seek: ms_seek,
    tell: ms_tell,
};

unsafe extern "system" fn ms_query_interface(
    this: *mut FUnknown,
    iid: *const TUID,
    obj: *mut *mut c_void,
) -> tresult {
    unsafe {
        if iid.is_null() || obj.is_null() {
            return kInvalidArgument;
        }
        let iid_ref = &*iid;
        if *iid_ref == FUnknown_iid || *iid_ref == IBStream_iid {
            ms_add_ref(this);
            *obj = this as *mut c_void;
            return kResultOk;
        }
        *obj = std::ptr::null_mut();
        kNoInterface
    }
}

unsafe extern "system" fn ms_add_ref(this: *mut FUnknown) -> uint32 {
    unsafe {
        let ms = this as *mut MemoryStream;
        let old = (*ms).ref_count.fetch_add(1, Ordering::Relaxed);
        old + 1
    }
}

unsafe extern "system" fn ms_release(this: *mut FUnknown) -> uint32 {
    unsafe {
        let ms = this as *mut MemoryStream;
        let old = (*ms).ref_count.fetch_sub(1, Ordering::Release);
        if old == 1 {
            std::sync::atomic::fence(Ordering::Acquire);
            drop(Box::from_raw(ms));
            return 0;
        }
        old - 1
    }
}

unsafe extern "system" fn ms_read(
    this: *mut IBStream,
    buffer: *mut c_void,
    num_bytes: int32,
    num_bytes_read: *mut int32,
) -> tresult {
    unsafe {
        let ms = this as *mut MemoryStream;
        if buffer.is_null() || num_bytes < 0 {
            return kInvalidArgument;
        }
        let available = (*ms).data.len().saturating_sub((*ms).pos);
        let to_read = (num_bytes as usize).min(available);
        if to_read > 0 {
            std::ptr::copy_nonoverlapping(
                (*ms).data.as_ptr().add((*ms).pos),
                buffer as *mut u8,
                to_read,
            );
            (*ms).pos += to_read;
        }
        if !num_bytes_read.is_null() {
            *num_bytes_read = to_read as int32;
        }
        kResultOk
    }
}

unsafe extern "system" fn ms_write(
    this: *mut IBStream,
    buffer: *mut c_void,
    num_bytes: int32,
    num_bytes_written: *mut int32,
) -> tresult {
    unsafe {
        let ms = this as *mut MemoryStream;
        if buffer.is_null() || num_bytes < 0 {
            return kInvalidArgument;
        }
        let n = num_bytes as usize;
        let end = (*ms).pos + n;
        if end > (*ms).data.len() {
            (*ms).data.resize(end, 0);
        }
        std::ptr::copy_nonoverlapping(
            buffer as *const u8,
            (*ms).data.as_mut_ptr().add((*ms).pos),
            n,
        );
        (*ms).pos += n;
        if !num_bytes_written.is_null() {
            *num_bytes_written = n as int32;
        }
        kResultOk
    }
}

unsafe extern "system" fn ms_seek(
    this: *mut IBStream,
    pos: int64,
    mode: int32,
    result: *mut int64,
) -> tresult {
    unsafe {
        let ms = this as *mut MemoryStream;
        let new_pos: i64 = match mode {
            m if m == kIBSeekSet as int32 => pos,
            m if m == kIBSeekCur as int32 => (*ms).pos as i64 + pos,
            m if m == kIBSeekEnd as int32 => (*ms).data.len() as i64 + pos,
            _ => return kInvalidArgument,
        };
        if new_pos < 0 {
            return kInvalidArgument;
        }
        (*ms).pos = new_pos as usize;
        if !result.is_null() {
            *result = new_pos;
        }
        kResultOk
    }
}

unsafe extern "system" fn ms_tell(this: *mut IBStream, pos: *mut int64) -> tresult {
    unsafe {
        let ms = this as *mut MemoryStream;
        if !pos.is_null() {
            *pos = (*ms).pos as int64;
        }
        kResultOk
    }
}

pub fn new_memory_stream() -> *mut MemoryStream {
    let ms = Box::new(MemoryStream {
        vtbl: &MEMORY_STREAM_VTBL,
        ref_count: AtomicU32::new(1),
        data: Vec::new(),
        pos: 0,
    });
    Box::into_raw(ms)
}

pub fn new_memory_stream_from_data(data: Vec<u8>) -> *mut MemoryStream {
    let ms = Box::new(MemoryStream {
        vtbl: &MEMORY_STREAM_VTBL,
        ref_count: AtomicU32::new(1),
        data,
        pos: 0,
    });
    Box::into_raw(ms)
}

/// # Safety
/// `ms` must be null or a memory stream this side still holds a reference to; it must not be used after this call.
pub unsafe fn release_memory_stream(ms: *mut MemoryStream) {
    if !ms.is_null() {
        unsafe {
            ms_release(ms as *mut FUnknown);
        }
    }
}

#[cfg(test)]
mod tests;
