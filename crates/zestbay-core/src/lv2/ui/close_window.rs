use super::*;

static GTK_DESTROYED: Mutex<Vec<u64>> = Mutex::new(Vec::new());
static DESTROYING_GTK_WINDOW: AtomicBool = AtomicBool::new(false);

pub(super) fn take_gtk_destroyed(instance_id: u64) -> bool {
    match GTK_DESTROYED.lock() {
        Ok(mut v) => match v.iter().position(|&id| id == instance_id) {
            Some(pos) => {
                v.swap_remove(pos);
                true
            }
            None => false,
        },
        Err(_) => false,
    }
}

pub(super) unsafe extern "C" fn on_window_destroy_multi(_widget: *mut c_void, data: *mut c_void) {
    if data.is_null() || DESTROYING_GTK_WINDOW.load(Ordering::Acquire) {
        return;
    }
    let instance_id = unsafe { *(data as *const u64) };
    log::info!("Plugin UI window destroyed for instance {}", instance_id);

    if let Ok(mut v) = GTK_DESTROYED.lock() {
        v.push(instance_id);
    }

    if let Ok(flags) = closing_flags().lock()
        && let Some(flag) = flags.get(&instance_id)
    {
        flag.store(true, Ordering::Release);
    }

    send_ui_command(UiCommand::Close {
        instance_id,
        destroyed_by_gtk: true,
        ack: None,
    });
}

pub(super) unsafe extern "C" fn destroy_instance_id_data(data: *mut c_void, _closure: *mut c_void) {
    if !data.is_null() {
        let _ = unsafe { Box::from_raw(data as *mut u64) };
    }
}

unsafe fn cleanup_ui(descriptor: *const Lv2UiDescriptor, handle: *mut c_void) {
    unsafe {
        if let Some(cleanup) = (*descriptor).cleanup {
            cleanup(handle);
        }
    }
}

unsafe fn destroy_ui(ws: WindowState, destroyed_by_gtk: bool) {
    unsafe {
        match ws.kind {
            WindowKind::Gtk {
                window,
                descriptor,
                handle,
            } => {
                if !destroyed_by_gtk && let Some(gtk) = zestbay_ui_toolkit::loaded_gtk3() {
                    DESTROYING_GTK_WINDOW.store(true, Ordering::Release);
                    gtk.destroy(window);
                    DESTROYING_GTK_WINDOW.store(false, Ordering::Release);
                }
                cleanup_ui(descriptor, handle);
            }
            WindowKind::X11 {
                embed,
                descriptor,
                handle,
            } => {
                cleanup_ui(descriptor, handle);
                drop(embed);
            }
            WindowKind::External {
                descriptor,
                handle,
                widget,
            } => {
                let ctrl = &*(ws.controller_ptr as *const UiController);
                if !ctrl.ui_closed.load(Ordering::Acquire)
                    && let Some(hide) = (*widget).hide
                {
                    hide(widget);
                }
                cleanup_ui(descriptor, handle);
            }
        }
        drop(Box::from_raw(ws.controller_ptr as *mut UiController));
        drop(ws._features);
    }
}

pub(super) fn handle_close_window(state: &mut UiThreadState, instance_id: u64, destroyed_by_gtk: bool) {
    let destroyed_by_gtk = take_gtk_destroyed(instance_id) || destroyed_by_gtk;
    let mut ws = match state.windows.remove(&instance_id) {
        Some(ws) => ws,
        None => return,
    };

    ws.timer.closing.store(true, Ordering::Release);
    ws.timer.target = UiTarget::None;
    let port_updates = ws.timer.port_updates.clone();

    unsafe { destroy_ui(ws, destroyed_by_gtk) };

    for atom_out in port_updates.atom_outputs.iter() {
        atom_out.set_listening(false);
    }

    if let Ok(mut flags) = closing_flags().lock() {
        flags.remove(&instance_id);
    }

    open_ui_set().lock().unwrap().remove(&instance_id);

    log::info!(
        "Plugin UI window closed and resources freed for instance {}",
        instance_id
    );

    if let Some(ref event_tx) = state.event_tx_cache {
        let _ = event_tx.send(PwEvent::Plugin(PluginEvent::PluginUiClosed { instance_id }));
    }
}
