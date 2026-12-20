use super::*;
use crate::nsm::Event;

impl AppController {
    pub(super) fn poll_nsm(mut self: Pin<&mut Self>) {
        let Some(nsm) = crate::nsm::get() else {
            return;
        };
        for event in nsm.take_events() {
            match event {
                Event::Save => {
                    log::info!("NSM: save requested");
                    self.as_mut().once_plugins_answer(AfterStates::SaveForSessionManager);
                }
                Event::ShowGui => self.as_mut().nsm_window(true),
                Event::HideGui => self.as_mut().nsm_window(false),
                Event::Open { path, .. } => {
                    log::warn!("NSM: asked to switch to {path} while running; ZestBay must be restarted for that");
                    nsm.error(
                        "/nsm/client/open",
                        crate::nsm::ERR_NOT_NOW,
                        "ZestBay can't switch sessions while running; restart it",
                    );
                }
                Event::SessionLoaded => log::info!("NSM: the whole session is loaded"),
                Event::AnnounceReply { .. } | Event::AnnounceError { .. } => {}
            }
        }
    }

    pub(super) fn finish_session_manager_save(self: Pin<&mut Self>) {
        let visible = self.rust().window_shown;
        self.save_session_files();
        let Some(nsm) = crate::nsm::get() else {
            return;
        };
        match crate::nsm::remember_gui(&crate::session::dir(), visible) {
            Ok(()) => nsm.reply("/nsm/client/save", "ZestBay saved"),
            Err(e) => nsm.error(
                "/nsm/client/save",
                crate::nsm::ERR_GENERAL,
                &format!("Could not save the window state: {e}"),
            ),
        }
    }

    fn nsm_window(mut self: Pin<&mut Self>, show: bool) {
        if let Some(ref tray) = self.rust().tray_state {
            tray.window_visible.store(show, std::sync::atomic::Ordering::Release);
            tray.refresh();
        }
        if show {
            self.as_mut().show_window_requested();
        } else {
            self.as_mut().hide_window_requested();
        }
        if let Some(nsm) = crate::nsm::get() {
            nsm.report_gui(show);
        }
    }

    pub(super) fn session_manager_name(&self) -> Option<String> {
        crate::nsm::get().map(|n| {
            if n.server_name.is_empty() {
                "a session manager".to_string()
            } else {
                n.server_name.clone()
            }
        })
    }
}
