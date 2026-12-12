use std::collections::HashMap;
use std::os::raw::c_void;
use std::sync::Mutex;
use std::sync::atomic::Ordering;

use vst3::Steinberg::Linux::IRunLoop_iid;
use vst3::Steinberg::Vst::{IEditController, ViewType};
use vst3::Steinberg::*;

use crate::clap::threading;
use crate::clap::x11::HostWindow;
use crate::plugin::types::PluginInstanceId;

use super::com_host::{HostRunLoop, run_loop_clear, run_loop_tick};

mod plug_frame;

use plug_frame::{HostPlugFrame, host_plug_frame_release, new_host_plug_frame};

struct Vst3GuiState {
    controller: *mut IEditController,
    view: *mut IPlugView,
    plug_frame: *mut HostPlugFrame,
    run_loop: *mut HostRunLoop,
    window: HostWindow,
    event_tx: std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
    pending_size: Option<ViewRect>,
}

unsafe impl Send for Vst3GuiState {}

static OPEN_GUIS: Mutex<Option<HashMap<PluginInstanceId, Vst3GuiState>>> = Mutex::new(None);

fn with_guis<F, R>(f: F) -> R
where
    F: FnOnce(&mut HashMap<PluginInstanceId, Vst3GuiState>) -> R,
{
    let mut lock = OPEN_GUIS.lock().unwrap_or_else(|e| e.into_inner());
    let map = lock.get_or_insert_with(HashMap::new);
    f(map)
}

/// # Safety
/// `controller_ptr` must be null or a live `IEditController` that outlives the GUI, and this must be called from the main thread.
pub unsafe fn open_vst3_gui(
    controller_ptr: *mut IEditController,
    instance_id: PluginInstanceId,
    display_name: &str,
    event_tx: &std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
    _cmd_tx: &std::sync::mpsc::Sender<crate::pipewire::PwCommand>,
) {
    threading::set_main_thread();

    if with_guis(|m| m.contains_key(&instance_id)) {
        log::warn!("VST3 GUI already open for instance {}", instance_id);
        return;
    }

    if controller_ptr.is_null() {
        log::warn!("VST3: no IEditController for instance {}", instance_id);
        return;
    }

    unsafe {
        let Some(view) = create_embeddable_view(controller_ptr, instance_id, display_name) else {
            return;
        };
        let (plug_frame, run_loop) = attach_plug_frame(view, instance_id);
        let (width, height) = initial_view_size(view, instance_id);

        let Some(window) = HostWindow::open(display_name, width, height) else {
            release_view(view, plug_frame, run_loop, false);
            return;
        };
        let x11_window = window.window;

        with_guis(|m| {
            m.insert(
                instance_id,
                Vst3GuiState {
                    controller: controller_ptr,
                    view,
                    plug_frame,
                    run_loop,
                    window,
                    event_tx: event_tx.clone(),
                    pending_size: None,
                },
            );
        });

        if !attach_view_to_window(view, x11_window, instance_id) {
            return;
        }

        log::info!("VST3 embedded X11 GUI opened for instance {}", instance_id);
        let _ = event_tx.send(crate::pipewire::PwEvent::Plugin(
            crate::pipewire::PluginEvent::PluginUiOpened { instance_id },
        ));
    }
}

unsafe fn create_embeddable_view(
    controller_ptr: *mut IEditController,
    instance_id: PluginInstanceId,
    display_name: &str,
) -> Option<*mut IPlugView> {
    unsafe {
        let view = ((*(*controller_ptr).vtbl).createView)(controller_ptr, ViewType::kEditor);
        if view.is_null() {
            log::warn!(
                "VST3: createView returned null for '{}' (instance {}). \
                 This plugin may not support embedded UI.",
                display_name,
                instance_id,
            );
            return None;
        }

        let supported =
            ((*(*view).vtbl).isPlatformTypeSupported)(view, kPlatformTypeX11EmbedWindowID);
        if supported != kResultOk {
            log::warn!(
                "VST3: plugin does not support X11EmbedWindowID (instance {})",
                instance_id
            );
            ((*(*view).vtbl).base.release)(view as *mut FUnknown);
            return None;
        }

        Some(view)
    }
}

unsafe fn attach_plug_frame(
    view: *mut IPlugView,
    instance_id: PluginInstanceId,
) -> (*mut HostPlugFrame, *mut HostRunLoop) {
    unsafe {
        let run_loop = super::com_host::new_host_run_loop();
        let plug_frame = new_host_plug_frame(instance_id, run_loop);
        ((*(*view).vtbl).setFrame)(view, plug_frame as *mut IPlugFrame);
        (plug_frame, run_loop)
    }
}

unsafe fn initial_view_size(view: *mut IPlugView, instance_id: PluginInstanceId) -> (u32, u32) {
    unsafe {
        let mut rect: ViewRect = std::mem::zeroed();
        let (width, height) = if ((*(*view).vtbl).getSize)(view, &mut rect) == kResultOk {
            (
                (rect.right - rect.left).max(100) as u32,
                (rect.bottom - rect.top).max(100) as u32,
            )
        } else {
            (800, 600)
        };
        log::info!("VST3 GUI size: {}x{} (instance {})", width, height, instance_id);
        (width, height)
    }
}

unsafe fn attach_view_to_window(
    view: *mut IPlugView,
    x11_window: std::os::raw::c_ulong,
    instance_id: PluginInstanceId,
) -> bool {
    unsafe {
        let attached = ((*(*view).vtbl).attached)(
            view,
            x11_window as *mut c_void,
            kPlatformTypeX11EmbedWindowID,
        );
        if attached != kResultOk {
            log::error!("VST3: IPlugView::attached failed (instance {})", instance_id);
            if let Some(state) = with_guis(|m| m.remove(&instance_id)) {
                let window = state.window;
                release_view(state.view, state.plug_frame, state.run_loop, false);
                drop(window);
            }
            return false;
        }

        with_guis(|m| {
            if let Some(s) = m.get(&instance_id) {
                s.window.flush();
            }
        });
        true
    }
}

unsafe fn release_view(
    view: *mut IPlugView,
    plug_frame: *mut HostPlugFrame,
    run_loop: *mut HostRunLoop,
    attached: bool,
) {
    unsafe {
        if attached {
            ((*(*view).vtbl).removed)(view);
        }
        ((*(*view).vtbl).setFrame)(view, std::ptr::null_mut());
        ((*(*view).vtbl).base.release)(view as *mut FUnknown);
        run_loop_clear(run_loop);
        host_plug_frame_release(plug_frame as *mut FUnknown);
        if !run_loop.is_null() {
            super::com_host::host_run_loop_release(run_loop as *mut FUnknown);
        }
    }
}

unsafe fn teardown(state: Vst3GuiState) {
    unsafe {
        release_view(state.view, state.plug_frame, state.run_loop, true);
    }
    drop(state.window);
}

pub fn idle() {
    if !threading::is_main_thread() {
        return;
    }
    let ids: Vec<PluginInstanceId> = with_guis(|m| m.keys().copied().collect());
    let mut to_close = Vec::new();
    for id in ids {
        let Some((view, run_loop, pending)) = with_guis(|m| {
            m.get_mut(&id)
                .map(|s| (s.view, s.run_loop, s.pending_size.take()))
        }) else {
            continue;
        };

        unsafe {
            run_loop_tick(run_loop);

            if let Some(mut rect) = pending {
                let w = (rect.right - rect.left).max(1) as u32;
                let h = (rect.bottom - rect.top).max(1) as u32;
                with_guis(|m| {
                    if let Some(s) = m.get(&id) {
                        s.window.resize(w, h);
                    }
                });
                ((*(*view).vtbl).onSize)(view, &mut rect);
            }
        }

        let close = with_guis(|m| match m.get_mut(&id) {
            Some(s) => unsafe { s.window.pump() },
            None => false,
        });
        if close {
            log::info!("VST3 GUI window close requested (instance {})", id);
            to_close.push(id);
        }
    }
    for id in to_close {
        if let Some(state) = with_guis(|m| m.remove(&id)) {
            let tx = state.event_tx.clone();
            unsafe { teardown(state) };
            let _ = tx.send(crate::pipewire::PwEvent::Plugin(
                crate::pipewire::PluginEvent::PluginUiClosed { instance_id: id },
            ));
            log::info!("VST3 GUI closed for instance {}", id);
        }
    }
}

pub fn close_vst3_gui(
    instance_id: PluginInstanceId,
    event_tx: &std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
) {
    if let Some(state) = with_guis(|m| m.remove(&instance_id)) {
        unsafe { teardown(state) };
        let _ = event_tx.send(crate::pipewire::PwEvent::Plugin(
            crate::pipewire::PluginEvent::PluginUiClosed { instance_id },
        ));
        log::info!("VST3 GUI closed for instance {}", instance_id);
    }
}

pub(crate) fn force_close_for_controller(controller: *mut IEditController) {
    if controller.is_null() {
        return;
    }
    let found = with_guis(|m| {
        let id = m
            .iter()
            .find(|(_, s)| std::ptr::eq(s.controller, controller))
            .map(|(id, _)| *id)?;
        m.remove(&id).map(|s| (id, s))
    });
    if let Some((id, state)) = found {
        let tx = state.event_tx.clone();
        unsafe { teardown(state) };
        let _ = tx.send(crate::pipewire::PwEvent::Plugin(
            crate::pipewire::PluginEvent::PluginUiClosed { instance_id: id },
        ));
        log::info!("VST3 GUI closed for instance {} (plugin dropped)", id);
    }
}
