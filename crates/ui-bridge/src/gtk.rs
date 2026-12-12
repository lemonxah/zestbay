use super::*;

unsafe extern "C" fn on_gtk_window_destroyed(_widget: *mut c_void, data: *mut c_void) {
    if !data.is_null() {
        unsafe { (*(data as *const AtomicBool)).store(true, Ordering::Release) };
    }
}

pub(super) fn open_gtk_ui(
    instance_id: u64,
    names: UiNames,
    title: String,
    control_values: Vec<(usize, f32)>,
    sample_rate: f32,
    windows: &mut HashMap<u64, Box<PluginUiWindow>>,
) -> BridgeMessage {
    let failed = |error: String| BridgeMessage::OpenFailed { instance_id, error };

    let gtk = match zestbay_ui_toolkit::gtk3() {
        Ok(gtk) => gtk,
        Err(error) => return failed(error),
    };
    let mut win = PluginUiWindow::new(instance_id, sample_rate, CString::default());

    unsafe {
        let (lib, descriptor, ui_handle, widget) = match instantiate_window_ui(&mut win, &names) {
            Ok(opened) => opened,
            Err(error) => return failed(error),
        };
        if widget.is_null() {
            if let Some(cleanup) = (*descriptor).cleanup {
                cleanup(ui_handle);
            }
            return failed("GTK3 UI gave no widget".into());
        }

        let c_title = CString::new(title).unwrap_or_else(|_| c"ZestBay Plugin".to_owned());
        let window = gtk.new_window(&c_title);
        if window.is_null() {
            if let Some(cleanup) = (*descriptor).cleanup {
                cleanup(ui_handle);
            }
            return failed("Cannot create the GTK3 window".into());
        }
        gtk.add(window, widget);

        win.gtk_window = window;
        win.ui_handle = ui_handle;
        win.descriptor = descriptor;
        win.idle_iface = idle_interface(descriptor);
        win._lib = lib;

        let destroyed = &win.gtk_destroyed as *const AtomicBool as *mut c_void;
        gtk.on_destroy(window, on_gtk_window_destroyed, destroyed, None);

        send_control_values(descriptor, ui_handle, &control_values);
        gtk.show_all(window);

        windows.insert(instance_id, win);

        BridgeMessage::Opened { instance_id }
    }
}
