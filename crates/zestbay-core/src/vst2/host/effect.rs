use super::callback::host_callback;
use super::*;

struct Library(*mut c_void);

impl Drop for Library {
    fn drop(&mut self) {
        unsafe {
            libc::dlclose(self.0);
        }
    }
}

pub(in crate::vst2) struct LoadedEffect {
    pub raw: *mut Effect,
    pub host: Box<HostData>,
    _library: Library,
}

impl LoadedEffect {
    pub unsafe fn open(path: &Path, id: i32, sample_rate: f64) -> Option<Self> {
        use std::os::unix::ffi::OsStrExt;
        let path_c = CString::new(path.as_os_str().as_bytes()).ok()?;
        let handle = unsafe { libc::dlopen(path_c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            log::debug!("VST2: cannot load {}", path.display());
            return None;
        }
        let library = Library(handle);
        let entry = unsafe { entry_point(handle) }?;
        let host = Box::new(HostData {
            sample_rate,
            current_id: id,
            directory: CString::new(path.parent()?.as_os_str().as_bytes()).ok()?,
            slots: OnceLock::new(),
            applied: OnceLock::new(),
            restart: AtomicBool::new(false),
            refresh: AtomicBool::new(false),
            resize: AtomicU64::new(0),
            position: AtomicU64::new(0),
            time: SharedTime::new(),
        });
        let raw = CONSTRUCTING.with(|slot| {
            let previous = slot.replace(&*host);
            let raw = unsafe { entry(host_callback) };
            slot.set(previous);
            raw
        });
        if raw.is_null() || unsafe { (*raw).magic != MAGIC || (*raw).dispatcher.is_none() } {
            return None;
        }
        unsafe {
            (*raw).reserved1 = (&*host as *const HostData) as isize;
        }
        let loaded = Self {
            raw,
            host,
            _library: library,
        };
        unsafe {
            command(raw, eff::OPEN, 0);
            dispatch(
                raw,
                eff::SAMPLE_RATE,
                0,
                0,
                std::ptr::null_mut(),
                sample_rate as f32,
            );
            command(raw, eff::BLOCK_SIZE, MAX_BLOCK as isize);
        }
        if !loaded.valid_counts() {
            return None;
        }
        Some(loaded)
    }

    pub fn valid_counts(&self) -> bool {
        unsafe {
            (0..=MAX_CHANNELS).contains(&(*self.raw).num_inputs)
                && (0..=MAX_CHANNELS).contains(&(*self.raw).num_outputs)
                && (0..=MAX_PARAMS).contains(&(*self.raw).num_params)
                && (0..=65536).contains(&(*self.raw).num_programs)
        }
    }

    pub fn can_process(&self) -> bool {
        unsafe { (*self.raw).process_replacing.is_some() || (*self.raw).process.is_some() }
    }

    pub fn accepts_midi(&self) -> bool {
        unsafe {
            (*self.raw).flags & IS_SYNTH != 0
                || dispatch(
                    self.raw,
                    eff::CAN_DO,
                    0,
                    0,
                    c"receiveVstMidiEvent".as_ptr().cast_mut().cast(),
                    0.0,
                ) > 0
                || dispatch(
                    self.raw,
                    eff::CAN_DO,
                    0,
                    0,
                    c"receiveVstEvents".as_ptr().cast_mut().cast(),
                    0.0,
                ) > 0
        }
    }

    pub fn parameters(&self) -> Vec<Vst2Param> {
        let mut params = Vec::new();
        unsafe {
            for i in 0..(*self.raw).num_params {
                let mut name = abi::text(self.raw, eff::PARAM_NAME, i);
                if name.is_empty() {
                    name = format!("Parameter {}", i + 1);
                }
                let mut properties: ParameterProperties = std::mem::zeroed();
                let has = dispatch(
                    self.raw,
                    eff::PARAM_PROPERTIES,
                    i,
                    0,
                    (&mut properties as *mut ParameterProperties).cast(),
                    0.0,
                ) != 0;
                let is_toggle = has && properties.flags & 1 != 0;
                let steps = if is_toggle {
                    1
                } else if has && properties.flags & 2 != 0 {
                    let span =
                        i64::from(properties.max_integer) - i64::from(properties.min_integer);
                    let step = if properties.flags & 8 != 0 {
                        properties.step_integer.max(1)
                    } else {
                        1
                    };
                    (span.max(0) / i64::from(step)).min(u32::MAX as i64) as u32
                } else {
                    0
                };
                params.push(Vst2Param {
                    port_index: i as usize,
                    name,
                    default: self.parameter(i),
                    is_toggle,
                    step_count: steps,
                });
            }
        }
        params
    }

    pub(super) fn parameter(&self, index: i32) -> f32 {
        let v = unsafe {
            (*self.raw)
                .get_parameter
                .map_or(0.0, |get| get(self.raw, index))
        };
        if v.is_finite() {
            v.clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
}

impl Drop for LoadedEffect {
    fn drop(&mut self) {
        unsafe {
            command(self.raw, eff::CLOSE, 0);
        }
    }
}

unsafe fn entry_point(handle: *mut c_void) -> Option<Entry> {
    let mut entry = unsafe { libc::dlsym(handle, c"VSTPluginMain".as_ptr()) };
    if entry.is_null() {
        entry = unsafe { libc::dlsym(handle, c"main".as_ptr()) };
    }
    if entry.is_null() {
        return None;
    }
    let entry: Entry = unsafe { std::mem::transmute(entry) };
    Some(entry)
}
