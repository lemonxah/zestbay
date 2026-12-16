use super::*;
use std::sync::atomic::Ordering;

impl qobject::AppController {
    pub(super) fn serve_tray_requests(mut self: Pin<&mut Self>) -> ControlFlow<()> {
        let tray_state = self.rust().tray_state.clone();
        if let Some(ref tray) = tray_state {
            if tray.quit_requested.load(Ordering::Acquire) {
                self.as_mut().request_quit();
                return ControlFlow::Break(());
            }
            self.as_mut().apply_tray_window_requests(tray);
            self.as_mut().open_plugin_ui_from_tray(tray);
            self.as_mut().run_tray_actions(tray);
        }
        ControlFlow::Continue(())
    }

    fn apply_tray_window_requests(mut self: Pin<&mut Self>, tray: &TrayState) {
        if tray.show_requested.swap(false, Ordering::AcqRel) {
            log::info!("Tray: show window requested — emitting signal to QML");
            tray.window_visible.store(true, Ordering::Release);
            self.as_mut().show_window_requested();
            tray.refresh();
        }
        if tray.hide_requested.swap(false, Ordering::AcqRel) {
            log::info!("Tray: hide window requested — emitting signal to QML");
            tray.window_visible.store(false, Ordering::Release);
            self.as_mut().hide_window_requested();
            tray.refresh();
        }
    }

    fn open_plugin_ui_from_tray(mut self: Pin<&mut Self>, tray: &TrayState) {
        if let Ok(mut req) = tray.open_plugin_ui.lock()
            && let Some(node_id) = req.take()
        {
            log::info!("Tray: open plugin UI requested for node_id={}", node_id);
            self.as_mut().open_plugin_ui(node_id);
        }
    }

    fn run_tray_actions(mut self: Pin<&mut Self>, tray: &TrayState) {
        for action in tray.take_actions() {
            use crate::tray::TrayAction;
            let ui_action = match action {
                TrayAction::AddPlugin => Some("add_plugin"),
                TrayAction::Rules => Some("rules"),
                TrayAction::Preferences => Some("preferences"),
                TrayAction::ToggleRules => {
                    let on = !self.rust().patchbay_enabled;
                    self.as_mut().toggle_patchbay(on);
                    None
                }
                TrayAction::ToggleExclusive => {
                    let on = !self.rust().patchbay_exclusive;
                    self.as_mut().toggle_patchbay_exclusive(on);
                    None
                }
                TrayAction::Extension { ext, item, checked } => {
                    self.extension_tray_clicked(&ext, &item, checked);
                    None
                }
                other => {
                    self.as_mut().handle_volume_tray_action(other);
                    None
                }
            };
            if let Some(name) = ui_action {
                tray.window_visible.store(true, Ordering::Release);
                self.as_mut().show_window_requested();
                self.as_mut().tray_action_requested(QString::from(name));
                tray.refresh();
            }
        }
    }
}
