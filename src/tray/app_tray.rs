use super::*;

const TRAY_PIXMAPS: [(i32, &[u8]); 3] = [
    (22, include_bytes!("../../images/zesttray-22.argb")),
    (32, include_bytes!("../../images/zesttray-32.argb")),
    (64, include_bytes!("../../images/zesttray-64.argb")),
];
const _: () = {
    let mut i = 0;
    while i < TRAY_PIXMAPS.len() {
        let (size, data) = TRAY_PIXMAPS[i];
        assert!(data.len() == (size * size * 4) as usize);
        i += 1;
    }
};

pub(super) struct ZestBayTray {
    pub(super) state: TrayState,
    icon_theme_path: String,
    scroll: ScrollSteps,
}

impl ksni::Tray for ZestBayTray {
    fn id(&self) -> String {
        "zestbay".into()
    }

    fn icon_theme_path(&self) -> String {
        self.icon_theme_path.clone()
    }

    fn icon_name(&self) -> String {
        String::new()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        TRAY_PIXMAPS
            .iter()
            .map(|&(size, data)| ksni::Icon {
                width: size,
                height: size,
                data: data.to_vec(),
            })
            .collect()
    }

    fn title(&self) -> String {
        "ZestBay".into()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::ApplicationStatus
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        let master = self.state.master.lock().unwrap_or_else(|e| e.into_inner()).clone();
        ksni::ToolTip {
            title: "ZestBay".into(),
            description: match master {
                Some(m) => format!("Master volume: {}\nScroll to change it, middle-click to mute", m.summary()),
                None => String::new(),
            },
            ..Default::default()
        }
    }

    fn scroll(&mut self, delta: i32, _orientation: ksni::Orientation) {
        let steps = up_steps(self.scroll.add(delta));
        if steps != 0 {
            self.state.push_action(TrayAction::MasterStep(steps));
        }
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.state.push_action(TrayAction::MasterMute);
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let currently_visible = self.state.window_visible.load(Ordering::Acquire);
        log::info!("Tray: activate (left-click), currently_visible={currently_visible}");
        if currently_visible {
            self.state.window_visible.store(false, Ordering::Release);
            self.state.hide_requested.store(true, Ordering::Release);
        } else {
            self.state.window_visible.store(true, Ordering::Release);
            self.state.show_requested.store(true, Ordering::Release);
        }
        crate::wake::request();
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.menu_items()
    }
}

pub fn spawn_tray() -> TrayState {
    let state = TrayState::new();
    let tray_state = state.clone();

    let icon_theme_path = {
        let mut path = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(|d| d.join("icons")))
            .unwrap_or_default();
        if !path.exists() {
            path = std::path::PathBuf::from("icons");
        }
        if path.exists() {
            path.to_string_lossy().into_owned()
        } else {
            String::new()
        }
    };

    std::thread::Builder::new()
        .name("zestbay-tray".into())
        .spawn(move || {
            let handle_slot = tray_state.handle.clone();
            let tray = ZestBayTray {
                state: tray_state,
                icon_theme_path,
                scroll: ScrollSteps::default(),
            };
            match tray.assume_sni_available(true).spawn() {
                Ok(handle) => {
                    *handle_slot.lock().unwrap_or_else(|e| e.into_inner()) = Some(handle);
                    loop {
                        std::thread::park();
                    }
                }
                Err(e) => {
                    log::warn!("Failed to create system tray icon: {}", e);
                    log::warn!("The application will still run but won't have a tray icon.");
                }
            }
        })
        .expect("Failed to spawn tray thread");

    state
}
