use super::*;

unsafe fn new_plugin_window(instance_id: u64, plugin_name: &str) -> Result<*mut c_void, OpenFailure> {
    unsafe {
        let window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        if window.is_null() {
            log::error!("Failed to create GTK window for instance {}", instance_id);
            return Err(OpenFailure::Failed);
        }

        let title = CString::new(format!("ZestBay — {}", plugin_name))
            .unwrap_or_else(|_| c"ZestBay — Plugin UI".to_owned());
        gtk_window_set_title(window, title.as_ptr());
        gtk_window_set_default_size(window, -1, -1);

        Ok(window)
    }
}

unsafe fn new_suil_host(window: *mut c_void, instance_id: u64) -> Result<*mut c_void, OpenFailure> {
    unsafe {
        let host = suil_host_new(
            Some(port_write_callback),
            Some(port_index_callback),
            None,
            None,
        );
        if host.is_null() {
            gtk_widget_destroy(window);
            log::error!("Failed to create suil host for instance {}", instance_id);
            return Err(OpenFailure::Failed);
        }

        Ok(host)
    }
}

unsafe fn new_suil_instance(
    req: &OpenUiRequest,
    window: *mut c_void,
    host: *mut c_void,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<*mut c_void, OpenFailure> {
    let instance_id = req.instance_id;
    unsafe {
        arm_crash_guard();
        let instance = if sigsetjmp(&raw mut CRASH_JUMP_BUF, 1) == 0 {
            suil_instance_new(
                host,
                controller_ptr,
                names.host_type.as_ptr(),
                names.plugin_uri.as_ptr(),
                names.ui_uri.as_ptr(),
                names.ui_type_uri.as_ptr(),
                names.bundle_path.as_ptr(),
                names.binary_path.as_ptr(),
                features.as_ptr(),
            )
        } else {
            ptr::null_mut()
        };
        disarm_crash_guard();

        if CRASH_CAUGHT.load(Ordering::SeqCst) {
            log::error!(
                "Plugin UI crashed during instantiation (SIGSEGV caught) for instance {}. \
                 This plugin's UI uses a framework (e.g. DPF/Pugl) that is not yet fully supported.",
                instance_id
            );
            gtk_widget_destroy(window);
            send_ui_error(
                req,
                "Plugin UI crashed during instantiation. This plugin's UI framework (DPF/Pugl) is not yet fully supported.".into(),
            );
            return Err(OpenFailure::Crashed);
        }

        if instance.is_null() {
            suil_host_free(host);
            gtk_widget_destroy(window);
            log::error!(
                "Failed to create suil instance for instance {}",
                instance_id
            );
            send_ui_error(req, "Failed to create suil instance".into());
            return Err(OpenFailure::Failed);
        }

        Ok(instance)
    }
}

unsafe fn connect_destroy_signal(window: *mut c_void, instance_id: u64) {
    unsafe {
        let destroy_signal = c"destroy";
        let id_data = Box::into_raw(Box::new(instance_id));
        g_signal_connect_data(
            window,
            destroy_signal.as_ptr(),
            Some(std::mem::transmute::<
                unsafe extern "C" fn(*mut c_void, *mut c_void),
                unsafe extern "C" fn(),
            >(on_window_destroy_multi)),
            id_data as *mut c_void,
            Some(destroy_instance_id_data),
            0,
        );
    }
}

unsafe fn suil_idle_interface(instance: *mut c_void) -> Option<&'static Lv2UiIdleInterface> {
    unsafe {
        let ext = suil_instance_extension_data(instance, LV2_UI_IDLE_INTERFACE.as_ptr());
        if ext.is_null() {
            None
        } else {
            Some(&*(ext as *const Lv2UiIdleInterface))
        }
    }
}

pub(super) unsafe fn open_suil_ui(
    req: &OpenUiRequest,
    plugin_name: &str,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<OpenedUi, OpenFailure> {
    let instance_id = req.instance_id;
    unsafe {
        let window = new_plugin_window(instance_id, plugin_name)?;
        let host = new_suil_host(window, instance_id)?;
        let instance = new_suil_instance(req, window, host, names, controller_ptr, features)?;

        let widget = suil_instance_get_widget(instance);
        if widget.is_null() {
            suil_instance_free(instance);
            suil_host_free(host);
            gtk_widget_destroy(window);
            log::error!("Failed to get UI widget for instance {}", instance_id);
            return Err(OpenFailure::Failed);
        }

        gtk_container_add(window, widget);

        let target = UiTarget::Suil(instance);
        send_control_values(target, &req.control_values);

        connect_destroy_signal(window, instance_id);

        gtk_widget_show_all(window);

        let idle_iface: Option<&'static Lv2UiIdleInterface> = suil_idle_interface(instance);
        if idle_iface.is_some() {
            log::info!("Plugin supports ui:idleInterface");
        }

        Ok(OpenedUi {
            kind: WindowKind::Suil {
                gtk_window: window,
                suil_instance: instance,
                suil_host: host,
            },
            target,
            idle_iface,
            ui_handle: suil_instance_get_handle(instance),
        })
    }
}
