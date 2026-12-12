use super::*;

pub(super) static UI_BRIDGE: Mutex<Option<crate::lv2::ui_bridge_client::UiBridgeClient>> = Mutex::new(None);
static UI_BRIDGE_SHUT_DOWN: AtomicBool = AtomicBool::new(false);

pub(super) fn with_bridge<R>(
    event_tx: &Sender<PwEvent>,
    cmd_tx: &Sender<PwCommand>,
    f: impl FnOnce(&mut crate::lv2::ui_bridge_client::UiBridgeClient) -> R,
) -> Option<R> {
    if UI_BRIDGE_SHUT_DOWN.load(Ordering::Acquire) {
        return None;
    }
    let mut guard = UI_BRIDGE.lock().ok()?;
    if let Some(client) = guard.as_mut()
        && !client.is_alive()
    {
        log::warn!("UI bridge process is no longer running — respawning on demand");
        if let Some(mut dead) = guard.take() {
            dead.shutdown();
        }
    }
    if guard.is_none() {
        match crate::lv2::ui_bridge_client::UiBridgeClient::spawn(event_tx.clone(), cmd_tx.clone()) {
            Ok(client) => {
                log::info!("UI bridge process spawned");
                *guard = Some(client);
            }
            Err(e) => {
                log::error!("Failed to spawn UI bridge: {}", e);
                return None;
            }
        }
    }
    guard.as_mut().map(f)
}

pub(super) fn shutdown_bridge() {
    UI_BRIDGE_SHUT_DOWN.store(true, Ordering::Release);
    let client = UI_BRIDGE.lock().ok().and_then(|mut g| g.take());
    if let Some(mut client) = client {
        client.shutdown();
    }
}

pub(super) fn ui_can_use_bridge(
    world: &lilv::World,
    ui_info: &Option<UiInfo>,
    port_updates: &crate::lv2::types::SharedPortUpdates,
) -> bool {
    let ui_type = ui_info.as_ref().map(|(_, t, _, _)| t.as_str());
    let is_x11_ui = ui_type == Some(LV2_UI_X11);
    let is_gtk3_ui = ui_type == Some(LV2_UI_GTK3);
    let is_external_ui = ui_type.is_some_and(|t| t == LV2_UI_EXTERNAL || t == LV2_UI_EXTERNAL_OLD);
    let bridgeable_type = is_x11_ui || is_gtk3_ui || is_external_ui;
    let access = ui_info
        .as_ref()
        .map(|(ui_uri, _, _, _)| ui_instance_access(world, ui_uri))
        .unwrap_or_default();
    let needs_instance = if is_x11_ui {
        access.required
            || ui_info
                .as_ref()
                .is_some_and(|(_, _, bundle, _)| bundle_mentions_instance_access(bundle))
    } else {
        access.required || access.optional || !port_updates.atom_outputs.is_empty()
    };
    bridgeable_type && !needs_instance
}
