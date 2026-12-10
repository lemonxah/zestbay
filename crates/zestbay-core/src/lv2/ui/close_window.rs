use super::*;

static GTK_DESTROYED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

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

pub(super) unsafe extern "C" fn close_window_idle_callback(data: *mut c_void) -> c_int {
    if !data.is_null() {
        let instance_id = unsafe { *Box::from_raw(data as *mut u64) };
        if let Ok(flags) = closing_flags().lock()
            && let Some(flag) = flags.get(&instance_id)
        {
            flag.store(true, Ordering::Release);
        }
        send_gtk_command(GtkCommand::Close {
            instance_id,
            destroyed_by_gtk: false,
            ack: None,
        });
    }
    0
}

pub(super) unsafe extern "C" fn on_window_destroy_multi(_widget: *mut c_void, data: *mut c_void) {
    if data.is_null() {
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

    send_gtk_command(GtkCommand::Close {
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

unsafe fn destroy_ui(ws: &WindowState, destroyed_by_gtk: bool) {
    unsafe {
        match ws.kind {
            WindowKind::Suil {
                gtk_window,
                suil_instance,
                suil_host,
            } => {
                if !destroyed_by_gtk {
                    gtk_widget_destroy(gtk_window);
                }
                suil_instance_free(suil_instance);
                suil_host_free(suil_host);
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
                if let Some(cleanup) = (*descriptor).cleanup {
                    cleanup(handle);
                }
            }
        }
    }
}

pub(super) fn handle_close_window(state: &mut GtkThreadState, instance_id: u64, destroyed_by_gtk: bool) {
    let destroyed_by_gtk = take_gtk_destroyed(instance_id) || destroyed_by_gtk;
    let ws = match state.windows.remove(&instance_id) {
        Some(ws) => ws,
        None => return,
    };

    unsafe {
        (*ws.timer_data).closing.store(true, Ordering::Release);

        if !(*ws.timer_data).timer_removed.load(Ordering::Acquire) {
            g_source_remove(ws.timer_source_id);
        }

        (*ws.timer_data).target = UiTarget::None;

        destroy_ui(&ws, destroyed_by_gtk);

        let timer_data = Box::from_raw(ws.timer_data);
        for atom_out in timer_data.port_updates.atom_outputs.iter() {
            atom_out.set_listening(false);
        }
        drop(timer_data);
        drop(Box::from_raw(ws.controller_ptr as *mut UiController));
    }
    drop(ws._features);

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
