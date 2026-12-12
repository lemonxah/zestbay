use super::*;

pub(super) struct UiNames {
    pub(super) plugin_uri: CString,
    pub(super) bundle: CString,
    pub(super) binary: CString,
    pub(super) ui_uri: CString,
}

pub(super) fn open_ui(msg: HostMessage, windows: &mut HashMap<u64, Box<PluginUiWindow>>) -> BridgeMessage {
    let HostMessage::Open {
        instance_id, plugin_uri, ui_uri, ui_type_uri, bundle_path, binary_path,
        title, control_values, urid_map, sample_rate, ..
    } = msg else {
        unreachable!()
    };

    if let Some(mut old) = windows.remove(&instance_id) {
        close_window(&mut old);
    }

    URID_MAPPER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .get_or_insert_with(UridMapper::new)
        .merge(urid_map);

    let failed = |error: String| BridgeMessage::OpenFailed { instance_id, error };

    let (Ok(c_binary), Ok(c_ui_uri), Ok(c_plugin_uri), Ok(c_bundle)) = (
        CString::new(binary_path.as_str()),
        CString::new(ui_uri.as_str()),
        CString::new(plugin_uri.as_str()),
        CString::new(bundle_path.as_str()),
    ) else {
        return failed("invalid path or URI".into());
    };

    let names = UiNames {
        plugin_uri: c_plugin_uri,
        bundle: c_bundle,
        binary: c_binary,
        ui_uri: c_ui_uri,
    };
    if ui_type_uri == LV2_UI_EXTERNAL || ui_type_uri == LV2_UI_EXTERNAL_OLD {
        return open_external_ui(instance_id, names, title, control_values, sample_rate, windows);
    }
    if ui_type_uri == LV2_UI_GTK3 {
        return open_gtk_ui(instance_id, names, title, control_values, sample_rate, windows);
    }

    open_embedded_ui(instance_id, names, title, control_values, sample_rate, windows)
}
