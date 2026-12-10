use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::plugin::types::PluginInstanceId;

use super::threading;
use super::x11::HostWindow;

type ClapPlugin = clap_sys::plugin::clap_plugin;

mod fds;
mod open;
mod timers;

use fds::*;
use timers::*;

pub use fds::CLAP_HOST_POSIX_FD_SUPPORT;
pub use open::open_clap_gui;
pub use timers::CLAP_HOST_TIMER_SUPPORT;

struct ClapGuiState {
    plugin: *const ClapPlugin,
    gui_ext: *const clap_sys::ext::gui::clap_plugin_gui,
    window: HostWindow,
    event_tx: std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
    pending_size: Option<(u32, u32)>,
    close_requested: bool,
    plugin_destroyed: bool,
}

unsafe impl Send for ClapGuiState {}

static OPEN_GUIS: Mutex<Option<HashMap<PluginInstanceId, ClapGuiState>>> = Mutex::new(None);

fn with_guis<F, R>(f: F) -> R
where
    F: FnOnce(&mut HashMap<PluginInstanceId, ClapGuiState>) -> R,
{
    let mut lock = OPEN_GUIS.lock().unwrap_or_else(|e| e.into_inner());
    let map = lock.get_or_insert_with(HashMap::new);
    f(map)
}

pub(crate) fn remove_plugin_callbacks(plugin: *const ClapPlugin) {
    with_timers(|t| t.retain(|_, e| !std::ptr::eq(e.plugin, plugin)));
    with_fds(|f| f.retain(|e| !std::ptr::eq(e.plugin, plugin)));
}

pub fn idle() {
    if !threading::is_main_thread() {
        return;
    }
    pump_windows();
    fire_timers();
    poll_fds();
}

fn pump_windows() {
    let ids: Vec<PluginInstanceId> = with_guis(|m| m.keys().copied().collect());
    let mut to_close = Vec::new();
    for id in ids {
        let close = with_guis(|m| {
            let Some(s) = m.get_mut(&id) else {
                return false;
            };
            unsafe {
                if let Some((w, h)) = s.pending_size.take() {
                    s.window.resize(w, h);
                }
                let user_close = s.window.pump();
                if user_close {
                    log::info!("CLAP GUI window close requested (instance {})", id);
                }
                user_close || s.close_requested
            }
        });
        if close {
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
            log::info!("CLAP GUI closed for instance {}", id);
        }
    }
}

unsafe fn plugin_ext<'a, T>(plugin: *const ClapPlugin, id: &std::ffi::CStr) -> Option<&'a T> {
    unsafe {
        let get_ext = (*plugin).get_extension?;
        let ext = get_ext(plugin, id.as_ptr());
        if ext.is_null() {
            None
        } else {
            Some(&*(ext as *const T))
        }
    }
}

unsafe fn destroy_plugin_gui(
    plugin: *const ClapPlugin,
    gui: &clap_sys::ext::gui::clap_plugin_gui,
    hide: bool,
) {
    unsafe {
        if hide && let Some(hide_fn) = gui.hide {
            hide_fn(plugin);
        }
        if let Some(destroy_fn) = gui.destroy {
            destroy_fn(plugin);
        }
    }
}

unsafe fn teardown(state: ClapGuiState) {
    if !state.plugin_destroyed {
        unsafe {
            destroy_plugin_gui(state.plugin, &*state.gui_ext, true);
        }
    }
    drop(state.window);
}

pub fn close_clap_gui(
    instance_id: PluginInstanceId,
    event_tx: &std::sync::mpsc::Sender<crate::pipewire::PwEvent>,
) {
    if let Some(state) = with_guis(|m| m.remove(&instance_id)) {
        unsafe { teardown(state) };
        let _ = event_tx.send(crate::pipewire::PwEvent::Plugin(
            crate::pipewire::PluginEvent::PluginUiClosed { instance_id },
        ));
        log::info!("CLAP GUI closed for instance {}", instance_id);
    }
}

pub(crate) fn force_close_for_plugin(plugin: *const ClapPlugin) {
    let found = with_guis(|m| {
        let id = m
            .iter()
            .find(|(_, s)| std::ptr::eq(s.plugin, plugin))
            .map(|(id, _)| *id)?;
        m.remove(&id).map(|s| (id, s))
    });
    if let Some((id, state)) = found {
        let tx = state.event_tx.clone();
        unsafe { teardown(state) };
        let _ = tx.send(crate::pipewire::PwEvent::Plugin(
            crate::pipewire::PluginEvent::PluginUiClosed { instance_id: id },
        ));
        log::info!("CLAP GUI closed for instance {} (plugin dropped)", id);
    }
}

#[allow(dead_code)]
pub fn is_gui_open(instance_id: PluginInstanceId) -> bool {
    with_guis(|m| m.contains_key(&instance_id))
}

unsafe fn host_plugin(host: *const clap_sys::host::clap_host) -> *const ClapPlugin {
    unsafe {
        if host.is_null() || (*host).host_data.is_null() {
            return std::ptr::null();
        }
        let hd = &*((*host).host_data as *const super::host::HostData);
        hd.plugin
    }
}

pub static CLAP_HOST_GUI: clap_sys::ext::gui::clap_host_gui = clap_sys::ext::gui::clap_host_gui {
    resize_hints_changed: Some(host_gui_resize_hints_changed),
    request_resize: Some(host_gui_request_resize),
    request_show: Some(host_gui_request_show),
    request_hide: Some(host_gui_request_hide),
    closed: Some(host_gui_closed),
};

unsafe extern "C" fn host_gui_resize_hints_changed(_host: *const clap_sys::host::clap_host) {
    log::debug!("CLAP host_gui: resize_hints_changed");
}

unsafe extern "C" fn host_gui_request_resize(
    host: *const clap_sys::host::clap_host,
    width: u32,
    height: u32,
) -> bool {
    log::debug!("CLAP host_gui: request_resize {}x{}", width, height);
    let plugin = unsafe { host_plugin(host) };
    if plugin.is_null() {
        return false;
    }
    let on_main = threading::is_main_thread();
    with_guis(|m| {
        let Some(s) = m.values_mut().find(|s| std::ptr::eq(s.plugin, plugin)) else {
            return false;
        };
        if on_main {
            unsafe { s.window.resize(width, height) };
        } else {
            s.pending_size = Some((width, height));
        }
        true
    })
}

unsafe extern "C" fn host_gui_request_show(_host: *const clap_sys::host::clap_host) -> bool {
    log::debug!("CLAP host_gui: request_show");
    true
}

unsafe extern "C" fn host_gui_request_hide(_host: *const clap_sys::host::clap_host) -> bool {
    log::debug!("CLAP host_gui: request_hide");
    true
}

unsafe extern "C" fn host_gui_closed(host: *const clap_sys::host::clap_host, was_destroyed: bool) {
    log::debug!("CLAP host_gui: closed (was_destroyed={})", was_destroyed);
    let plugin = unsafe { host_plugin(host) };
    with_guis(|m| {
        if let Some(s) = m.values_mut().find(|s| std::ptr::eq(s.plugin, plugin)) {
            s.close_requested = true;
            s.plugin_destroyed |= was_destroyed;
        }
    });
}

unsafe fn callback_plugin(host: *const clap_sys::host::clap_host) -> *const ClapPlugin {
    let p = unsafe { host_plugin(host) };
    if !p.is_null() {
        return p;
    }
    CURRENT_PLUGIN_PTR.with(|cell| cell.get())
}

pub static CLAP_HOST_THREAD_CHECK: clap_sys::ext::thread_check::clap_host_thread_check =
    clap_sys::ext::thread_check::clap_host_thread_check {
        is_main_thread: Some(host_is_main_thread),
        is_audio_thread: Some(host_is_audio_thread),
    };

unsafe extern "C" fn host_is_main_thread(_host: *const clap_sys::host::clap_host) -> bool {
    threading::is_main_thread()
}

unsafe extern "C" fn host_is_audio_thread(_host: *const clap_sys::host::clap_host) -> bool {
    threading::is_audio_thread()
}

thread_local! {
    static CURRENT_PLUGIN_PTR: std::cell::Cell<*const ClapPlugin> =
        const { std::cell::Cell::new(std::ptr::null()) };
}

pub fn with_current_plugin<F, R>(plugin: *const ClapPlugin, f: F) -> R
where
    F: FnOnce() -> R,
{
    CURRENT_PLUGIN_PTR.with(|cell| {
        let old = cell.get();
        cell.set(plugin);
        let result = f();
        cell.set(old);
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remove_plugin_callbacks_only_touches_that_plugin() {
        let a = 0x1000usize as *const ClapPlugin;
        let b = 0x2000usize as *const ClapPlugin;
        let far = Instant::now() + Duration::from_secs(3600);
        with_timers(|t| {
            t.insert(9_000_001, TimerEntry { plugin: a, period: Duration::from_secs(1), next_due: far });
            t.insert(9_000_002, TimerEntry { plugin: b, period: Duration::from_secs(1), next_due: far });
        });
        with_fds(|f| {
            f.push(FdEntry { plugin: a, fd: 1001, flags: 1 });
            f.push(FdEntry { plugin: b, fd: 1002, flags: 1 });
        });

        remove_plugin_callbacks(a);

        assert!(with_timers(|t| !t.contains_key(&9_000_001) && t.contains_key(&9_000_002)));
        assert!(with_fds(|f| !f.iter().any(|e| e.fd == 1001) && f.iter().any(|e| e.fd == 1002)));

        remove_plugin_callbacks(b);
        assert!(with_timers(|t| !t.contains_key(&9_000_002)));
    }
}
