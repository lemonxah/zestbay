use super::*;

const LOCAL_URID_BASE: u32 = 1 << 30;

pub(super) struct UridMapper {
    map: HashMap<String, u32>,
    next_id: u32,
}

impl UridMapper {
    pub(super) fn new() -> Self {
        Self { map: HashMap::new(), next_id: LOCAL_URID_BASE }
    }

    pub(super) fn merge(&mut self, entries: Vec<(String, u32)>) {
        for (uri, id) in entries {
            self.map.insert(uri, id);
        }
    }

    fn map_uri(&mut self, uri: &str) -> u32 {
        if let Some(&id) = self.map.get(uri) {
            return id;
        }
        let id = self.next_id;
        self.next_id += 1;
        self.map.insert(uri.to_string(), id);
        id
    }
}

pub(super) static URID_MAPPER: Mutex<Option<UridMapper>> = Mutex::new(None);

pub(super) fn map_uri(uri: &str) -> u32 {
    let mut guard = URID_MAPPER.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(UridMapper::new).map_uri(uri)
}

pub(super) unsafe extern "C" fn urid_map_callback(_handle: *mut c_void, uri: *const c_char) -> u32 {
    if uri.is_null() {
        return 0;
    }
    let uri_str = unsafe { CStr::from_ptr(uri) }.to_str().unwrap_or("");
    map_uri(uri_str)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_urids_do_not_collide_with_host() {
        let mut m = UridMapper::new();
        m.merge(vec![("urn:a".into(), 1), ("urn:b".into(), 2)]);
        assert_eq!(m.map_uri("urn:a"), 1);
        assert!(m.map_uri("urn:new") >= LOCAL_URID_BASE);
    }
}
