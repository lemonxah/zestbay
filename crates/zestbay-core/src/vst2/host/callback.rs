use super::*;

thread_local! {
    static TIME: UnsafeCell<TimeInfo> = UnsafeCell::new(TimeInfo::default());
}

pub(super) unsafe extern "C" fn host_callback(
    effect: *mut Effect,
    opcode: i32,
    index: i32,
    value: isize,
    ptr: *mut c_void,
    opt: f32,
) -> isize {
    match opcode {
        1 => return 2400,
        32 | 33 => return unsafe { write_host_name(ptr) },
        34 => return 1200,
        37 => return unsafe { host_can_do(ptr) },
        38 => return 1,
        _ => {}
    }
    let Some(data) = (unsafe { callback_data(effect) }) else {
        return 0;
    };
    match opcode {
        0 => automate(data, index, opt),
        2 => data.current_id as isize,
        6 => 1,
        7 => time_info(data),
        13 => {
            data.restart.store(true, Ordering::Release);
            1
        }
        15 if index > 0 && index <= 16384 && value > 0 && value <= 16384 => {
            data.resize
                .store(((index as u64) << 32) | value as u64, Ordering::Release);
            1
        }
        16 => data.sample_rate as isize,
        17 => MAX_BLOCK as isize,
        22 => 1,
        23 => {
            if threading::is_audio_thread() {
                2
            } else {
                1
            }
        }
        24 => 1,
        41 => data.directory.as_ptr() as isize,
        42 => {
            data.refresh.store(true, Ordering::Release);
            1
        }
        43 | 44 => 1,
        _ => 0,
    }
}

#[inline]
unsafe fn write_host_name(ptr: *mut c_void) -> isize {
    if !ptr.is_null() {
        unsafe { std::ptr::copy_nonoverlapping(c"ZestBay".as_ptr(), ptr.cast(), 8) };
        return 1;
    }
    0
}

#[inline]
unsafe fn host_can_do(ptr: *mut c_void) -> isize {
    if ptr.is_null() {
        return 0;
    }
    let name = unsafe { CStr::from_ptr(ptr.cast()) }.to_bytes();
    match name {
        b"sendVstEvents" | b"sendVstMidiEvent" | b"sendVstTimeInfo" | b"sizeWindow"
        | b"startStopProcess" | b"shellCategory" | b"supportShell" => 1,
        _ => 0,
    }
}

#[inline]
unsafe fn callback_data<'a>(effect: *mut Effect) -> Option<&'a HostData> {
    let data = CONSTRUCTING.with(|slot| slot.get());
    let data = if !data.is_null() {
        data
    } else if !effect.is_null() {
        unsafe { (*effect).reserved1 as *const HostData }
    } else {
        std::ptr::null()
    };
    unsafe { data.as_ref() }
}

#[inline]
fn automate(data: &HostData, index: i32, opt: f32) -> isize {
    if opt.is_finite()
        && index >= 0
        && let Some(slot) = data
            .slots
            .get()
            .and_then(|s| s.control_inputs.get(index as usize))
    {
        let value = opt.clamp(0.0, 1.0);
        if let Some(applied) = data.applied.get().and_then(|a| a.get(index as usize)) {
            applied.store(value);
        }
        slot.value.store(value);
    }
    0
}

#[inline]
fn time_info(data: &HostData) -> isize {
    TIME.with(|time| unsafe {
        let info = &mut *time.get();
        *info = TimeInfo {
            sample_pos: data.position.load(Ordering::Relaxed) as f64,
            sample_rate: data.sample_rate,
            ..TimeInfo::default()
        };
        time.get() as isize
    })
}
