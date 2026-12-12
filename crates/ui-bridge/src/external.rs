use super::*;

pub(super) fn open_external_ui(
    instance_id: u64,
    names: UiNames,
    title: String,
    control_values: Vec<(usize, f32)>,
    sample_rate: f32,
    windows: &mut HashMap<u64, Box<PluginUiWindow>>,
) -> BridgeMessage {
    let failed = |error: String| BridgeMessage::OpenFailed { instance_id, error };

    let mut win = PluginUiWindow::new(instance_id, sample_rate, CString::new(title).unwrap_or_default());
    win.external_host = ExternalUiHost {
        ui_closed: Some(external_ui_closed),
        plugin_human_id: win.human_id.as_ptr(),
    };
    let host = &mut win.external_host as *mut ExternalUiHost as *mut c_void;
    win.add_feature(LV2_EXTERNAL_UI_HOST_URI, host);
    win.add_feature(LV2_EXTERNAL_UI_DEPRECATED_URI, host);

    unsafe {
        let (lib, descriptor, ui_handle, widget) = match instantiate_window_ui(&mut win, &names) {
            Ok(opened) => opened,
            Err(error) => return failed(error),
        };
        let widget = widget as *mut ExternalUiWidget;
        if widget.is_null() {
            if let Some(cleanup) = (*descriptor).cleanup {
                cleanup(ui_handle);
            }
            return failed("External UI gave no widget".into());
        }

        send_control_values(descriptor, ui_handle, &control_values);

        if let Some(show) = (*widget).show {
            show(widget);
        }

        win.ui_handle = ui_handle;
        win.descriptor = descriptor;
        win.external = widget;
        win._lib = lib;
        windows.insert(instance_id, win);

        BridgeMessage::Opened { instance_id }
    }
}
