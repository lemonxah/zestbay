use super::*;

const MAX_STATE: usize = 64 * 1024 * 1024;

#[derive(serde::Serialize, serde::Deserialize)]
struct SavedState {
    version: u32,
    unique_id: i32,
    program: Option<i32>,
    chunk: Option<Vec<u8>>,
    parameters: Vec<f32>,
}

impl Vst2PluginInstance {
    pub fn get_state(&self) -> Option<Vec<u8>> {
        let already_suspended = self.parked.get();
        if !already_suspended && !self.gate.suspend(Duration::from_secs(1)) {
            return None;
        }
        let captured = self.capture_suspended();
        if !already_suspended {
            self.gate.resume();
        }
        serde_json::to_vec(&captured?).ok()
    }

    fn capture_suspended(&self) -> Option<SavedState> {
        if !self.loaded.valid_counts() {
            return None;
        }
        if !self.needs_restart()
            && unsafe { (*self.loaded.raw).num_params as usize == self.params.len() }
        {
            self.apply_parameters();
        }
        let raw = self.loaded.raw;
        unsafe {
            let chunk = if (*raw).flags & PROGRAM_CHUNKS != 0 {
                let mut ptr: *mut c_void = std::ptr::null_mut();
                let size = dispatch(
                    raw,
                    eff::GET_CHUNK,
                    0,
                    0,
                    (&mut ptr as *mut *mut c_void).cast(),
                    0.0,
                );
                if size <= 0 || size as usize > MAX_STATE || ptr.is_null() {
                    return None;
                }
                Some(std::slice::from_raw_parts(ptr.cast::<u8>(), size as usize).to_vec())
            } else {
                None
            };
            let program = if (*raw).num_programs > 0 {
                Some(command(raw, eff::GET_PROGRAM, 0) as i32)
            } else {
                None
            };
            Some(SavedState {
                version: 1,
                unique_id: (*raw).unique_id,
                program,
                chunk,
                parameters: (0..(*raw).num_params)
                    .map(|i| self.loaded.parameter(i))
                    .collect(),
            })
        }
    }
}

pub(super) fn restore_state(loaded: &LoadedEffect, blob: &[u8]) -> bool {
    if blob.len() > MAX_STATE * 5 {
        return false;
    }
    let Ok(state) = serde_json::from_slice::<SavedState>(blob) else {
        return false;
    };
    let raw = loaded.raw;
    unsafe {
        if state.version != 1 || state.unique_id != (*raw).unique_id {
            return false;
        }
        if let Some(chunk) = state.chunk {
            if (*raw).flags & PROGRAM_CHUNKS == 0 || chunk.is_empty() || chunk.len() > MAX_STATE {
                return false;
            }
            dispatch(
                raw,
                eff::SET_CHUNK,
                0,
                chunk.len() as isize,
                chunk.as_ptr().cast_mut().cast(),
                0.0,
            );
        } else {
            if let Some(program) = state.program
                && program >= 0
                && program < (*raw).num_programs
            {
                command(raw, eff::SET_PROGRAM, program as isize);
            }
            if let Some(set) = (*raw).set_parameter {
                for (i, value) in state
                    .parameters
                    .iter()
                    .take((*raw).num_params.max(0) as usize)
                    .enumerate()
                {
                    if value.is_finite() {
                        set(raw, i as i32, value.clamp(0.0, 1.0));
                    }
                }
            }
        }
    }
    true
}
