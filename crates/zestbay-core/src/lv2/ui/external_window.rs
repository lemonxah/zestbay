use super::*;

pub(super) unsafe fn show_external_ui(req: &OpenUiRequest, widget: *mut ExternalUiWidget) -> Result<(), OpenFailure> {
    unsafe {
        if let Some(show) = (*widget).show {
            arm_crash_guard();
            if sigsetjmp(&raw mut CRASH_JUMP_BUF, 1) == 0 {
                show(widget);
            }
            disarm_crash_guard();
            if CRASH_CAUGHT.load(Ordering::SeqCst) {
                return crashed(req, "The plugin UI crashed while showing its window".into());
            }
        }
        Ok(())
    }
}

pub(super) unsafe fn open_external_ui(
    req: &OpenUiRequest,
    names: &UiCStrings,
    controller_ptr: *mut c_void,
    features: &UiHostFeatures,
) -> Result<OpenedUi, OpenFailure> {
    let instance_id = req.instance_id;

    unsafe {
        let ui = instantiate_ui(req, names, controller_ptr, features)?;
        let widget = ui.widget as *mut ExternalUiWidget;
        if widget.is_null() {
            ui.cleanup();
            return fail(req, "The plugin UI did not give a window to show".into());
        }

        let target = UiTarget::External {
            descriptor: ui.descriptor,
            handle: ui.handle,
            widget,
        };
        send_control_values(target, &req.control_values);

        show_external_ui(req, widget)?;
        log::info!("External plugin UI shown for instance {}", instance_id);

        Ok(OpenedUi {
            kind: WindowKind::External {
                descriptor: ui.descriptor,
                handle: ui.handle,
                widget,
            },
            target,
            idle_iface: None,
            ui_handle: ui.handle,
        })
    }
}
