use super::*;

use zestbay_ui_toolkit::EmbedWindow;

pub(super) unsafe fn instantiate_window_ui(
    win: &mut PluginUiWindow,
    names: &UiNames,
) -> Result<(*mut c_void, *const LV2UI_Descriptor, *mut c_void, *mut c_void), String> {
    unsafe {
        let (lib, descriptor) = load_ui_descriptor(&names.binary, &names.ui_uri)?;
        let Some(instantiate_fn) = (*descriptor).instantiate else {
            libc::dlclose(lib);
            return Err("UI cannot be instantiated".into());
        };
        let controller_ptr = win.controller_ptr();
        let features = win.feature_list();
        let (ui_handle, widget) = instantiate_ui(instantiate_fn, descriptor, names, controller_ptr, features);
        if ui_handle.is_null() {
            libc::dlclose(lib);
            return Err("UI instantiate returned null".into());
        }
        Ok((lib, descriptor, ui_handle, widget))
    }
}

pub(super) fn open_embedded_ui(
    instance_id: u64,
    names: UiNames,
    title: String,
    control_values: Vec<(usize, f32)>,
    sample_rate: f32,
    windows: &mut HashMap<u64, Box<PluginUiWindow>>,
) -> BridgeMessage {
    let failed = |error: String| BridgeMessage::OpenFailed { instance_id, error };

    let embed = match EmbedWindow::new(&title) {
        Ok(embed) => embed,
        Err(error) => return failed(error),
    };
    let mut win = PluginUiWindow::new(instance_id, sample_rate, CString::default());
    let parent = embed.parent();
    win.resize = Some(embed.resize_feature());
    win.embed = Some(embed);
    let resize = win.resize.as_mut().map_or(ptr::null_mut(), |r| r as *mut _ as *mut c_void);
    win.add_feature(LV2_UI_PARENT_URI, parent);
    win.add_feature(LV2_UI_RESIZE_URI, resize);

    unsafe {
        let (lib, ui_descriptor, ui_handle, _) = match instantiate_window_ui(&mut win, &names) {
            Ok(opened) => opened,
            Err(error) => return failed(error),
        };

        win.ui_handle = ui_handle;
        win.descriptor = ui_descriptor;
        win.idle_iface = idle_interface(ui_descriptor);
        win._lib = lib;
        send_control_values(ui_descriptor, ui_handle, &control_values);
        if let Some(embed) = &win.embed {
            embed.show();
        }

        windows.insert(instance_id, win);

        BridgeMessage::Opened { instance_id }
    }
}
