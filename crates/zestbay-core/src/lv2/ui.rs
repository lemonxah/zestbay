use std::collections::HashMap;
use std::ffi::{CStr, CString};
use std::os::raw::{c_char, c_int, c_uint, c_void};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use crate::lv2::urid::UridMapper;
use crate::pipewire::{PluginEvent, PwCommand, PwEvent};

mod bridge;
mod close_window;
mod controller;
mod crash_guard;
mod external_window;
mod features;
mod ffi;
mod instance;
mod open_window;
mod select;
mod target;
#[cfg(test)]
mod tests;
mod timer;
mod ui_thread;
mod window_ui;

use bridge::*;
use close_window::*;
use controller::*;
use crash_guard::*;
use external_window::*;
use features::*;
use ffi::*;
use instance::*;
use open_window::*;
use select::*;
use target::*;
use timer::*;
use ui_thread::*;
use window_ui::*;

const CLOSE_TIMEOUT: Duration = Duration::from_secs(2);

fn merge_live_control_values(
    control_values: &mut Vec<(usize, f32)>,
    port_updates: &super::types::SharedPortUpdates,
) {
    for slot in port_updates
        .control_inputs
        .iter()
        .chain(port_updates.control_outputs.iter())
    {
        let value = slot.value.load();
        match control_values.iter_mut().find(|(idx, _)| *idx == slot.port_index) {
            Some(entry) => entry.1 = value,
            None => control_values.push((slot.port_index, value)),
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn open_plugin_ui(
    plugin_uri: &str,
    instance_id: u64,
    cmd_tx: Sender<PwCommand>,
    event_tx: Sender<PwEvent>,
    control_values: Vec<(usize, f32)>,
    port_updates: super::types::SharedPortUpdates,
    urid_mapper: Arc<UridMapper>,
    lv2_handle: *mut c_void,
    extension_data_fn: Option<unsafe extern "C" fn(*const c_char) -> *const c_void>,
) {
    let mut control_values = control_values;
    merge_live_control_values(&mut control_values, &port_updates);

    let sample_rate = super::host::sample_rate_for_handle(lv2_handle).unwrap_or_else(|| {
        log::warn!("LV2 UI: unknown sample rate for instance {}, assuming 48000", instance_id);
        48000.0
    }) as f32;

    let world = world_with_ui(plugin_uri);
    let (ui_info, display_name) = find_ui_info(&world, plugin_uri);

    if ui_can_use_bridge(&world, &ui_info, &port_updates)
        && let Some((ref ui_uri, ref ui_type_uri, ref bundle_path, ref binary_path)) = ui_info
    {
        let opened = with_bridge(&event_tx, &cmd_tx, |client| {
            log::info!("Using UI bridge for {} ({})", plugin_uri, ui_type_uri);
            client.open_ui(
                instance_id,
                plugin_uri,
                ui_uri,
                ui_type_uri,
                bundle_path,
                binary_path,
                &display_name,
                control_values.clone(),
                &urid_mapper,
                sample_rate,
                port_updates.clone(),
            )
        });
        if opened == Some(true) {
            return;
        }
        log::warn!("UI bridge not available, falling back to an in-process UI");
    }

    let ui_tx = ensure_ui_thread();
    let tx = ui_tx.lock().unwrap();
    let _ = tx.send(UiCommand::Open(OpenUiRequest {
        plugin_uri: plugin_uri.to_string(),
        instance_id,
        cmd_tx,
        event_tx,
        control_values,
        port_updates,
        urid_mapper,
        lv2_handle,
        extension_data_fn,
        sample_rate,
    }));
}

pub enum UiCloseStatus {
    Closed,
    Pending(PendingUiClose),
}

pub struct PendingUiClose(std::sync::mpsc::Receiver<()>);

impl PendingUiClose {
    pub fn is_done(&self) -> bool {
        !matches!(self.0.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty))
    }
}

pub fn close_plugin_ui(instance_id: u64) -> UiCloseStatus {
    if let Ok(mut guard) = UI_BRIDGE.lock()
        && let Some(client) = guard.as_mut()
    {
        client.close_ui(instance_id);
    }

    if UI_CMD_TX.get().is_none() {
        return UiCloseStatus::Closed;
    }

    if on_ui_thread() {
        send_ui_command(UiCommand::Close {
            instance_id,
            destroyed_by_gtk: false,
            ack: None,
        });
        return UiCloseStatus::Closed;
    }

    let (ack_tx, ack_rx) = std::sync::mpsc::channel::<()>();
    if !send_ui_command(UiCommand::Close {
        instance_id,
        destroyed_by_gtk: false,
        ack: Some(ack_tx),
    }) {
        return UiCloseStatus::Closed;
    }
    match ack_rx.recv_timeout(CLOSE_TIMEOUT) {
        Ok(()) | Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => UiCloseStatus::Closed,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
            log::warn!(
                "Timed out waiting for the plugin UI thread to close the UI of instance {}",
                instance_id
            );
            UiCloseStatus::Pending(PendingUiClose(ack_rx))
        }
    }
}

pub fn shutdown_ui_thread() {
    send_ui_command(UiCommand::Shutdown);
    shutdown_bridge();
}
