use super::*;

impl ClapPluginInstance {
    pub fn get_state(&self) -> Option<Vec<u8>> {
        if self.state_ext.is_null() {
            return None;
        }
        unsafe {
            let save = (*self.state_ext).save?;
            let mut buf: Vec<u8> = Vec::new();
            let stream = clap_ostream {
                ctx: &mut buf as *mut Vec<u8> as *mut c_void,
                write: Some(ostream_write),
            };
            if save(self.plugin, &stream) {
                Some(buf)
            } else {
                log::warn!("CLAP: state.save failed for {}", self.display_name);
                None
            }
        }
    }

    /// # Safety
    /// Call only from the main thread while no other thread is loading or saving this plugin's state.
    #[allow(dead_code)]
    pub unsafe fn set_state(&self, blob: &[u8]) -> bool {
        if self.state_ext.is_null() {
            return false;
        }
        let ok = unsafe { load_state(self.plugin, self.state_ext, blob) };
        if !ok {
            log::warn!("CLAP: state.load failed for {}", self.display_name);
        }
        self.refresh_param_values();
        ok
    }
}

pub(super) unsafe fn restore_state(
    plugin_ptr: *const clap_plugin,
    plugin_id: &str,
    state: Option<&[u8]>,
) -> *const clap_plugin_state {
    unsafe {
        let state_ext =
            get_plugin_ext::<clap_plugin_state>(plugin_ptr, clap_sys::ext::state::CLAP_EXT_STATE);
        if let Some(blob) = state
            && !load_state(plugin_ptr, state_ext, blob)
        {
            log::warn!("CLAP: restoring saved state failed for {}", plugin_id);
        }
        state_ext
    }
}

unsafe fn load_state(
    plugin: *const clap_plugin,
    state_ext: *const clap_plugin_state,
    blob: &[u8],
) -> bool {
    if state_ext.is_null() {
        return false;
    }
    unsafe {
        let Some(load) = (*state_ext).load else {
            return false;
        };
        let mut reader = StreamReader { data: blob, pos: 0 };
        let stream = clap_istream {
            ctx: &mut reader as *mut StreamReader as *mut c_void,
            read: Some(istream_read),
        };
        load(plugin, &stream)
    }
}

unsafe extern "C" fn ostream_write(
    stream: *const clap_ostream,
    buffer: *const c_void,
    size: u64,
) -> i64 {
    unsafe {
        if stream.is_null() || (buffer.is_null() && size > 0) {
            return -1;
        }
        let buf = &mut *((*stream).ctx as *mut Vec<u8>);
        let n = size.min(i64::MAX as u64) as usize;
        if n > 0 {
            buf.extend_from_slice(std::slice::from_raw_parts(buffer as *const u8, n));
        }
        n as i64
    }
}

struct StreamReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl StreamReader<'_> {
    fn read_into(&mut self, out: &mut [u8]) -> usize {
        let n = out.len().min(self.data.len() - self.pos);
        out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        n
    }
}

unsafe extern "C" fn istream_read(
    stream: *const clap_istream,
    buffer: *mut c_void,
    size: u64,
) -> i64 {
    unsafe {
        if stream.is_null() || (buffer.is_null() && size > 0) {
            return -1;
        }
        let reader = &mut *((*stream).ctx as *mut StreamReader);
        let n = size.min(i64::MAX as u64) as usize;
        if n == 0 {
            return 0;
        }
        let out = std::slice::from_raw_parts_mut(buffer as *mut u8, n);
        reader.read_into(out) as i64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_streams_roundtrip_with_partial_reads() {
        let mut buf: Vec<u8> = Vec::new();
        let os = clap_ostream {
            ctx: &mut buf as *mut Vec<u8> as *mut c_void,
            write: Some(ostream_write),
        };
        let data = b"hello clap state";
        unsafe {
            assert_eq!(ostream_write(&os, data.as_ptr() as *const c_void, 5), 5);
            assert_eq!(
                ostream_write(&os, data[5..].as_ptr() as *const c_void, (data.len() - 5) as u64),
                (data.len() - 5) as i64
            );
        }
        assert_eq!(&buf, data);

        let mut reader = StreamReader { data: &buf, pos: 0 };
        let is = clap_istream {
            ctx: &mut reader as *mut StreamReader as *mut c_void,
            read: Some(istream_read),
        };
        let mut out = [0u8; 10];
        unsafe {
            assert_eq!(istream_read(&is, out.as_mut_ptr() as *mut c_void, 10), 10);
            assert_eq!(&out, &data[..10]);
            assert_eq!(istream_read(&is, out.as_mut_ptr() as *mut c_void, 10), 6);
            assert_eq!(&out[..6], &data[10..]);
            assert_eq!(istream_read(&is, out.as_mut_ptr() as *mut c_void, 10), 0);
        }
    }
}
