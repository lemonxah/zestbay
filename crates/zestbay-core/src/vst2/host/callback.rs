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

pub(super) fn fill_time_info(info: &mut TimeInfo, time: &crate::tempo::BlockTime) {
    use super::abi::time_flags::*;
    *info = TimeInfo {
        sample_pos: time.frame as f64,
        sample_rate: time.sample_rate,
        ppq: time.quarters(),
        tempo: time.bpm,
        bar_start: time.bar_start_quarters(),
        signature_numerator: time.beats_per_bar as i32,
        signature_denominator: time.beat_unit as i32,
        flags: PPQ_VALID
            | TEMPO_VALID
            | BARS_VALID
            | SIGNATURE_VALID
            | if time.playing { PLAYING } else { 0 },
        ..TimeInfo::default()
    };
}

#[inline]
fn time_info(data: &HostData) -> isize {
    TIME.with(|time| unsafe {
        let info = &mut *time.get();
        fill_time_info(info, &data.time.load(data.sample_rate));
        time.get() as isize
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_info_reports_tempo_bars_and_signature() {
        use super::super::abi::time_flags::*;
        let meter = crate::tempo::Meter {
            bpm: 150.0,
            beats_per_bar: 4,
            beat_unit: 4,
        };
        let mut info = TimeInfo::default();
        fill_time_info(&mut info, &crate::tempo::BlockTime::at(48000 * 2, 48000.0, meter));
        assert_eq!(info.tempo, 150.0);
        assert_eq!(info.ppq, 5.0);
        assert_eq!(info.bar_start, 4.0);
        assert_eq!(info.sample_pos, 96000.0);
        assert_eq!((info.signature_numerator, info.signature_denominator), (4, 4));
        for flag in [PLAYING, PPQ_VALID, TEMPO_VALID, BARS_VALID, SIGNATURE_VALID] {
            assert_ne!(info.flags & flag, 0);
        }
    }

    #[test]
    fn shared_time_round_trips_a_block() {
        let shared = SharedTime::new();
        let meter = crate::tempo::Meter {
            bpm: 97.5,
            beats_per_bar: 7,
            beat_unit: 8,
        };
        let block = crate::tempo::BlockTime::at(12345, 44100.0, meter);
        shared.store(&block);
        assert_eq!(shared.load(44100.0), block);
    }
}
