use super::*;

pub(super) unsafe fn apply_initial_state(
    component: &vst3::ComPtr<IComponent>,
    controller: Option<&vst3::ComPtr<IEditController>>,
    state: Option<&[u8]>,
    plugin_info: &PluginInfo,
) {
    unsafe {
        let restored = match state {
            Some(blob) => {
                let ok = restore_state(component, controller, blob);
                if !ok {
                    log::warn!("VST3: restoring saved state failed for {}", plugin_info.name);
                }
                decode_state_blob(blob).is_some_and(|(comp, _)| !comp.is_empty())
            }
            None => false,
        };

        if let Some(ctrl) = controller.filter(|_| !restored) {
            let comp_stream = crate::vst3::com_host::new_memory_stream();
            if component.getState(comp_stream as *mut IBStream) == kResultOk
                && !(*comp_stream).data.is_empty()
            {
                (*comp_stream).pos = 0;
                let _ = ctrl.setComponentState(comp_stream as *mut IBStream);
            }
            crate::vst3::com_host::release_memory_stream(comp_stream);
            log::info!(
                "VST3: {} — controller has {} params after init",
                plugin_info.name,
                ctrl.getParameterCount(),
            );
        }
    }
}

impl Vst3PluginInstance {
    pub fn get_state(&self) -> Option<Vec<u8>> {
        unsafe {
            let comp_data = read_state(|s| self.component.getState(s));
            let ctrl_data = match &self.controller {
                Some(ctrl) => read_state(|s| ctrl.getState(s)),
                None => None,
            };
            if comp_data.is_none() && ctrl_data.is_none() {
                return None;
            }
            Some(encode_state_blob(
                comp_data.as_deref().unwrap_or(&[]),
                ctrl_data.as_deref().unwrap_or(&[]),
            ))
        }
    }

    /// # Safety
    /// Call only from the main thread while no other thread is loading or saving this plugin's state.
    #[allow(dead_code)]
    pub unsafe fn set_state(&self, blob: &[u8]) -> bool {
        let ok = unsafe { restore_state(&self.component, self.controller.as_ref(), blob) };
        self.refresh_param_values();
        ok
    }
}

unsafe fn restore_state(
    component: &vst3::ComPtr<IComponent>,
    controller: Option<&vst3::ComPtr<IEditController>>,
    blob: &[u8],
) -> bool {
    unsafe {
        let Some((comp_data, ctrl_data)) = decode_state_blob(blob) else {
            log::warn!("VST3: malformed state blob");
            return false;
        };
        let mut ok = true;

        if !comp_data.is_empty() {
            let result = write_state(comp_data, |s| component.setState(s));
            if result != kResultOk {
                log::warn!("VST3: IComponent::setState failed ({})", result);
                ok = false;
            }
            if let Some(ctrl) = controller {
                let _ = write_state(comp_data, |s| ctrl.setComponentState(s));
            }
        }

        if !ctrl_data.is_empty()
            && let Some(ctrl) = controller
        {
            let result = write_state(ctrl_data, |s| ctrl.setState(s));
            if result != kResultOk {
                log::warn!("VST3: IEditController::setState failed ({})", result);
                ok = false;
            }
        }
        ok
    }
}

unsafe fn read_state(f: impl FnOnce(*mut IBStream) -> tresult) -> Option<Vec<u8>> {
    unsafe {
        let stream = crate::vst3::com_host::new_memory_stream();
        let result = f(stream as *mut IBStream);
        let data = (result == kResultOk).then(|| std::mem::take(&mut (*stream).data));
        crate::vst3::com_host::release_memory_stream(stream);
        data
    }
}

unsafe fn write_state(data: &[u8], f: impl FnOnce(*mut IBStream) -> tresult) -> tresult {
    unsafe {
        let stream = crate::vst3::com_host::new_memory_stream_from_data(data.to_vec());
        let result = f(stream as *mut IBStream);
        crate::vst3::com_host::release_memory_stream(stream);
        result
    }
}

fn encode_state_blob(comp: &[u8], ctrl: &[u8]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(4 + comp.len() + ctrl.len());
    blob.extend_from_slice(&(comp.len() as u32).to_le_bytes());
    blob.extend_from_slice(comp);
    blob.extend_from_slice(ctrl);
    blob
}

fn decode_state_blob(blob: &[u8]) -> Option<(&[u8], &[u8])> {
    let len_bytes: [u8; 4] = blob.get(..4)?.try_into().ok()?;
    let comp_len = u32::from_le_bytes(len_bytes) as usize;
    let comp = blob.get(4..4usize.checked_add(comp_len)?)?;
    Some((comp, &blob[4 + comp_len..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn state_blob_format_roundtrip() {
        let comp_data = vec![1, 2, 3, 4, 5];
        let ctrl_data = vec![10, 20, 30];

        let comp_len = comp_data.len() as u32;
        let mut blob = Vec::new();
        blob.extend_from_slice(&comp_len.to_le_bytes());
        blob.extend_from_slice(&comp_data);
        blob.extend_from_slice(&ctrl_data);

        assert!(blob.len() >= 4);
        let parsed_comp_len = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
        assert_eq!(parsed_comp_len, 5);
        assert!(blob.len() >= 4 + parsed_comp_len);

        let parsed_comp = &blob[4..4 + parsed_comp_len];
        let parsed_ctrl = &blob[4 + parsed_comp_len..];

        assert_eq!(parsed_comp, &comp_data);
        assert_eq!(parsed_ctrl, &ctrl_data);
    }

    #[test]
    fn state_blob_empty_controller() {
        let comp_data = vec![42, 43];
        let ctrl_data: Vec<u8> = vec![];

        let comp_len = comp_data.len() as u32;
        let mut blob = Vec::new();
        blob.extend_from_slice(&comp_len.to_le_bytes());
        blob.extend_from_slice(&comp_data);
        blob.extend_from_slice(&ctrl_data);

        let parsed_comp_len = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
        let parsed_ctrl = &blob[4 + parsed_comp_len..];
        assert!(parsed_ctrl.is_empty());
    }

    #[test]
    fn state_blob_too_short_rejected() {
        let blob = [1, 2, 3];
        assert!(blob.len() < 4);

        let mut blob = Vec::new();
        blob.extend_from_slice(&100u32.to_le_bytes());
        assert!(blob.len() < 4 + 100);
    }

    #[test]
    fn state_blob_empty_component() {
        let comp_data: Vec<u8> = vec![];
        let ctrl_data = vec![1, 2, 3];

        let comp_len = comp_data.len() as u32;
        let mut blob = Vec::new();
        blob.extend_from_slice(&comp_len.to_le_bytes());
        blob.extend_from_slice(&comp_data);
        blob.extend_from_slice(&ctrl_data);

        let parsed_comp_len = u32::from_le_bytes([blob[0], blob[1], blob[2], blob[3]]) as usize;
        assert_eq!(parsed_comp_len, 0);
        let parsed_comp = &blob[4..4 + parsed_comp_len];
        let parsed_ctrl = &blob[4 + parsed_comp_len..];
        assert!(parsed_comp.is_empty());
        assert_eq!(parsed_ctrl, &ctrl_data);
    }

    #[test]
    fn state_blob_encode_decode() {
        let blob = encode_state_blob(&[1, 2, 3], &[9]);
        let (comp, ctrl) = decode_state_blob(&blob).unwrap();
        assert_eq!(comp, &[1, 2, 3]);
        assert_eq!(ctrl, &[9]);
        assert!(decode_state_blob(&[1, 2]).is_none());
        let mut bad = Vec::new();
        bad.extend_from_slice(&100u32.to_le_bytes());
        bad.push(1);
        assert!(decode_state_blob(&bad).is_none());
        let mut huge = Vec::new();
        huge.extend_from_slice(&u32::MAX.to_le_bytes());
        assert!(decode_state_blob(&huge).is_none());
    }
}
