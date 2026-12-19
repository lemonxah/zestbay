use ksni::menu::*;

use super::*;

impl VolumeIcon {
    pub(super) fn menu_items(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            self.summary_item(),
            self.mute_item(),
            ksni::MenuItem::Separator,
            self.icon_style_submenu(),
            self.icon_colour_submenu(),
            self.first_letter_item(),
            ksni::MenuItem::Separator,
            Self::show_window_item(),
            Self::remove_from_tray_item(),
        ]
    }

    fn summary_item(&self) -> ksni::MenuItem<Self> {
        StandardItem {
            label: self.entry.summary(),
            icon_data: self.entry.png(22),
            enabled: false,
            ..Default::default()
        }
        .into()
    }

    fn mute_item(&self) -> ksni::MenuItem<Self> {
        CheckmarkItem {
            label: "Mute".into(),
            checked: self.entry.muted,
            activate: Box::new(|icon: &mut Self| {
                icon.state.push_action(TrayAction::NodeMute(icon.entry.key.clone()))
            }),
            ..Default::default()
        }
        .into()
    }

    fn icon_style_submenu(&self) -> ksni::MenuItem<Self> {
        let look = &self.entry.look;
        SubMenu {
            label: "Icon style".into(),
            submenu: vec![
                RadioGroup {
                    selected: IconStyle::ALL.iter().position(|s| *s == look.style).unwrap_or(0),
                    select: Box::new(|icon: &mut Self, i| {
                        if let Some(style) = IconStyle::ALL.get(i) {
                            icon.state.push_action(TrayAction::IconStyle(icon.entry.key.clone(), *style));
                        }
                    }),
                    options: IconStyle::ALL
                        .iter()
                        .map(|&style| RadioItem {
                            label: style.label().into(),
                            icon_data: self.entry.preview(Look { style, ..look.clone() }),
                            ..Default::default()
                        })
                        .collect(),
                }
                .into(),
            ],
            ..Default::default()
        }
        .into()
    }

    fn icon_colour_submenu(&self) -> ksni::MenuItem<Self> {
        let look = &self.entry.look;
        let custom = !COLORS.iter().any(|(key, _, _)| *key == look.color);
        SubMenu {
            label: "Icon colour".into(),
            submenu: vec![
                RadioGroup {
                    selected: COLORS.iter().position(|(key, _, _)| *key == look.color).unwrap_or(COLORS.len()),
                    select: Box::new(|icon: &mut Self, i| {
                        if let Some((key, _, _)) = COLORS.get(i) {
                            icon.state.push_action(TrayAction::IconColor(icon.entry.key.clone(), key.to_string()));
                        }
                    }),
                    options: COLORS
                        .iter()
                        .map(|(key, label, _)| RadioItem {
                            label: label.to_string(),
                            icon_data: self.entry.preview(Look { color: key.to_string(), ..look.clone() }),
                            ..Default::default()
                        })
                        .chain(custom.then(|| RadioItem {
                            label: format!("Custom ({})", look.color),
                            icon_data: self.entry.preview(look.clone()),
                            ..Default::default()
                        }))
                        .collect(),
                }
                .into(),
            ],
            ..Default::default()
        }
        .into()
    }

    fn first_letter_item(&self) -> ksni::MenuItem<Self> {
        let look = &self.entry.look;
        CheckmarkItem {
            label: "Show first letter".into(),
            checked: look.letter.is_some(),
            activate: Box::new(|icon: &mut Self| {
                let on = icon.entry.look.letter.is_none();
                icon.state.push_action(TrayAction::IconLetter(icon.entry.key.clone(), on))
            }),
            ..Default::default()
        }
        .into()
    }

    fn show_window_item() -> ksni::MenuItem<Self> {
        StandardItem {
            label: "Show ZestBay".into(),
            icon_name: "window-restore".into(),
            activate: Box::new(|icon: &mut Self| {
                icon.state.window_visible.store(true, Ordering::Release);
                icon.state.show_requested.store(true, Ordering::Release);
                crate::wake::request();
            }),
            ..Default::default()
        }
        .into()
    }

    fn remove_from_tray_item() -> ksni::MenuItem<Self> {
        StandardItem {
            label: "Remove from tray".into(),
            icon_name: "list-remove".into(),
            activate: Box::new(|icon: &mut Self| {
                icon.state.push_action(TrayAction::RemoveFromTray(icon.entry.key.clone()))
            }),
            ..Default::default()
        }
        .into()
    }
}
