use super::*;

use zestbay_ui_toolkit::EmbedWindow;

fn window_title(plugin_name: &str) -> String {
    format!("ZestBay - {}", plugin_name)
}

unsafe fn connect_destroy_signal(gtk: &zestbay_ui_toolkit::Gtk3, window: *mut c_void, instance_id: u64) {
    unsafe {
        let id_data = Box::into_raw(Box::new(instance_id));
        gtk.on_destroy(
            window,
            on_window_destroy_multi,
            id_data as *mut c_void,
            Some(destroy_instance_id_data),
        );
    }
}

pub(super) unsafe fn open_gtk_ui(
    req: &OpenUiRequest,
    plugin_name: &str,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<OpenedUi, OpenFailure> {
    let gtk = match zestbay_ui_toolkit::gtk3() {
        Ok(gtk) => gtk,
        Err(error) => return fail(req, format!("This plugin UI needs GTK3: {error}")),
    };

    unsafe {
        let ui = instantiate_ui(req, names, controller_ptr, features)?;
        if ui.widget.is_null() {
            ui.cleanup();
            return fail(req, "The plugin UI did not give a widget to show".into());
        }

        let title = CString::new(window_title(plugin_name))
            .unwrap_or_else(|_| c"ZestBay - Plugin UI".to_owned());
        let window = gtk.new_window(&title);
        if window.is_null() {
            ui.cleanup();
            return fail(req, "Cannot create the GTK3 window".into());
        }
        gtk.add(window, ui.widget);

        let target = ui.target();
        send_control_values(target, &req.control_values);

        connect_destroy_signal(gtk, window, req.instance_id);
        gtk.show_all(window);

        Ok(OpenedUi {
            kind: WindowKind::Gtk {
                window,
                descriptor: ui.descriptor,
                handle: ui.handle,
            },
            target,
            idle_iface: ui.idle_interface(),
            ui_handle: ui.handle,
        })
    }
}

pub(super) unsafe fn open_x11_ui(
    req: &OpenUiRequest,
    plugin_name: &str,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &mut UiHostFeatures,
) -> Result<OpenedUi, OpenFailure> {
    let embed = match EmbedWindow::new(&window_title(plugin_name)) {
        Ok(embed) => embed,
        Err(error) => return fail(req, error),
    };
    features.enable_embedding(embed.parent(), embed.resize_feature());

    unsafe {
        let ui = match instantiate_ui(req, names, controller_ptr, features) {
            Ok(ui) => ui,
            Err(OpenFailure::Crashed) => {
                std::mem::forget(embed);
                return Err(OpenFailure::Crashed);
            }
            Err(failure) => return Err(failure),
        };

        let target = ui.target();
        send_control_values(target, &req.control_values);
        embed.show();

        Ok(OpenedUi {
            kind: WindowKind::X11 {
                embed,
                descriptor: ui.descriptor,
                handle: ui.handle,
            },
            target,
            idle_iface: ui.idle_interface(),
            ui_handle: ui.handle,
        })
    }
}
