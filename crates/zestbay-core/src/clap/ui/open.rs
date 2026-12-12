use super::*;

/// # Safety
/// `plugin_ptr` must point to a live, initialized CLAP plugin that outlives the GUI, and this must be called from the main thread.
pub unsafe fn open_clap_gui(
    plugin_ptr: *const ClapPlugin,
    instance_id: PluginInstanceId,
    display_name: &str,
    event_tx: &std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
    _cmd_tx: &std::sync::mpsc::Sender<crate::pipewire::PwCommand>,
) {
    threading::set_main_thread();

    if with_guis(|m| m.contains_key(&instance_id)) {
        log::warn!("CLAP GUI already open for instance {}", instance_id);
        return;
    }

    unsafe {
        let Some(gui) = create_embedded_gui(plugin_ptr, instance_id) else {
            return;
        };
        let (width, height) = embedded_gui_size(plugin_ptr, gui, instance_id);

        let Some(window) = HostWindow::open(display_name, width, height) else {
            destroy_plugin_gui(plugin_ptr, gui, true);
            return;
        };
        let x11_window = window.window;

        with_guis(|m| {
            m.insert(
                instance_id,
                ClapGuiState {
                    plugin: plugin_ptr,
                    gui_ext: gui as *const _,
                    window,
                    event_tx: event_tx.clone(),
                    pending_size: None,
                    close_requested: false,
                    plugin_destroyed: false,
                },
            );
        });

        if !set_gui_parent(plugin_ptr, gui, x11_window) {
            log::error!("CLAP gui.set_parent failed (instance {})", instance_id);
            if let Some(state) = with_guis(|m| m.remove(&instance_id)) {
                teardown(state);
            }
            return;
        }

        show_gui(plugin_ptr, gui, instance_id);

        log::info!("CLAP embedded X11 GUI opened for instance {}", instance_id);
        let _ = event_tx.send(crate::pipewire::PwEvent::Plugin(
            crate::pipewire::PluginEvent::PluginUiOpened { instance_id },
        ));
    }
}

unsafe fn create_embedded_gui<'a>(
    plugin_ptr: *const ClapPlugin,
    instance_id: PluginInstanceId,
) -> Option<&'a clap_sys::ext::gui::clap_plugin_gui> {
    unsafe {
        let Some(gui) = plugin_ext::<clap_sys::ext::gui::clap_plugin_gui>(
            plugin_ptr,
            clap_sys::ext::gui::CLAP_EXT_GUI,
        ) else {
            log::warn!(
                "CLAP plugin does not support gui extension (instance {})",
                instance_id
            );
            return None;
        };

        let supported = match gui.is_api_supported {
            Some(f) => f(plugin_ptr, clap_sys::ext::gui::CLAP_WINDOW_API_X11.as_ptr(), false),
            None => false,
        };
        if !supported {
            log::warn!(
                "CLAP plugin does not support embedded X11 GUI (instance {})",
                instance_id
            );
            return None;
        }

        let created = with_current_plugin(plugin_ptr, || match gui.create {
            Some(create_fn) => create_fn(
                plugin_ptr,
                clap_sys::ext::gui::CLAP_WINDOW_API_X11.as_ptr(),
                false,
            ),
            None => false,
        });
        if !created {
            log::warn!(
                "CLAP gui.create (embedded) returned false (instance {})",
                instance_id
            );
            destroy_plugin_gui(plugin_ptr, gui, false);
            return None;
        }

        Some(gui)
    }
}

unsafe fn embedded_gui_size(
    plugin_ptr: *const ClapPlugin,
    gui: &clap_sys::ext::gui::clap_plugin_gui,
    instance_id: PluginInstanceId,
) -> (u32, u32) {
    unsafe {
        let mut width: u32 = 800;
        let mut height: u32 = 600;
        if let Some(get_size) = gui.get_size
            && !get_size(plugin_ptr, &mut width, &mut height)
        {
            width = 800;
            height = 600;
        }
        log::info!(
            "CLAP embedded GUI size: {}x{} (instance {})",
            width,
            height,
            instance_id
        );

        (width, height)
    }
}

unsafe fn set_gui_parent(
    plugin_ptr: *const ClapPlugin,
    gui: &clap_sys::ext::gui::clap_plugin_gui,
    x11_window: clap_sys::ext::gui::clap_xwnd,
) -> bool {
    unsafe {
        let clap_window = clap_sys::ext::gui::clap_window {
            api: clap_sys::ext::gui::CLAP_WINDOW_API_X11.as_ptr(),
            specific: clap_sys::ext::gui::clap_window_handle { x11: x11_window },
        };
        match gui.set_parent {
            Some(set_parent) => set_parent(plugin_ptr, &clap_window),
            None => false,
        }
    }
}

unsafe fn show_gui(
    plugin_ptr: *const ClapPlugin,
    gui: &clap_sys::ext::gui::clap_plugin_gui,
    instance_id: PluginInstanceId,
) {
    unsafe {
        if let Some(show_fn) = gui.show {
            show_fn(plugin_ptr);
        }
        with_guis(|m| {
            if let Some(s) = m.get(&instance_id) {
                s.window.flush();
            }
        });
    }
}
