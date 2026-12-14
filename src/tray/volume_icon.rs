use super::*;

pub(super) fn tray_id(key: &str) -> String {
    let slug: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c.to_ascii_lowercase() } else { '_' })
        .collect();
    format!("zestbay_volume_{slug}")
}

pub(super) struct VolumeIcon {
    pub(super) state: TrayState,
    pub(super) entry: VolumeEntry,
    scroll: ScrollSteps,
}

impl ksni::Tray for VolumeIcon {
    fn id(&self) -> String {
        tray_id(&self.entry.key)
    }

    fn title(&self) -> String {
        self.entry.name.clone()
    }

    fn category(&self) -> ksni::Category {
        ksni::Category::Hardware
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        self.entry.pixmaps()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.entry.summary(),
            description: "Scroll to change the volume, middle-click to mute".into(),
            icon_pixmap: self.entry.pixmaps(),
            ..Default::default()
        }
    }

    fn scroll(&mut self, delta: i32, _orientation: ksni::Orientation) {
        let steps = up_steps(self.scroll.add(delta));
        if steps != 0 {
            self.state.push_action(TrayAction::NodeStep(self.entry.key.clone(), steps));
        }
    }

    fn secondary_activate(&mut self, _x: i32, _y: i32) {
        self.state.push_action(TrayAction::NodeMute(self.entry.key.clone()));
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.state.push_action(TrayAction::NodeMute(self.entry.key.clone()));
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        self.menu_items()
    }
}

pub(super) fn spawn_volume_icons(state: TrayState) -> Option<Sender<Vec<VolumeEntry>>> {
    let (tx, rx) = std::sync::mpsc::channel::<Vec<VolumeEntry>>();
    let spawned = std::thread::Builder::new()
        .name("zestbay-volume-tray".into())
        .spawn(move || run_volume_icons(state, rx));
    match spawned {
        Ok(_) => Some(tx),
        Err(e) => {
            log::warn!("Could not start the volume tray icons: {e}");
            None
        }
    }
}

fn run_volume_icons(state: TrayState, rx: Receiver<Vec<VolumeEntry>>) {
    let mut icons: HashMap<String, ksni::blocking::Handle<VolumeIcon>> = HashMap::new();
    while let Ok(mut entries) = rx.recv() {
        while let Ok(newer) = rx.try_recv() {
            entries = newer;
        }
        icons.retain(|key, handle| {
            let keep = entries.iter().any(|e| &e.key == key) && !handle.is_closed();
            if !keep {
                handle.shutdown().wait();
            }
            keep
        });
        for entry in entries {
            if let Some(handle) = icons.get(&entry.key) {
                handle.update(|icon| {
                    if icon.entry != entry {
                        icon.entry = entry.clone();
                    }
                });
                continue;
            }
            let key = entry.key.clone();
            let icon = VolumeIcon {
                state: state.clone(),
                entry,
                scroll: ScrollSteps::default(),
            };
            match icon.assume_sni_available(true).spawn() {
                Ok(handle) => {
                    icons.insert(key, handle);
                }
                Err(e) => log::warn!("Could not add a volume tray icon for {key}: {e}"),
            }
        }
    }
}
