use ksni::menu::*;
use zestbay_ctl::{MenuItem, MenuKind};

use super::*;

fn push(tray: &mut ZestBayTray, ext: &str, item: &str, checked: Option<bool>) {
    tray.state.push_action(TrayAction::Extension { ext: ext.to_string(), item: item.to_string(), checked });
}

fn radio_group(ext: &str, run: &[MenuItem]) -> ksni::MenuItem<ZestBayTray> {
    let ids: Vec<String> = run.iter().map(|i| i.id.clone()).collect();
    let ext = ext.to_string();
    RadioGroup {
        selected: run.iter().position(|i| i.checked).unwrap_or(run.len()),
        select: Box::new(move |tray: &mut ZestBayTray, index| {
            if let Some(id) = ids.get(index) {
                push(tray, &ext, id, Some(true));
            }
        }),
        options: run
            .iter()
            .map(|i| RadioItem {
                label: i.label.clone(),
                enabled: i.enabled,
                icon_name: i.icon.clone(),
                ..Default::default()
            })
            .collect(),
    }
    .into()
}

fn one(ext: &str, item: &MenuItem, depth: usize) -> Option<ksni::MenuItem<ZestBayTray>> {
    let id = item.id.clone();
    let owner = ext.to_string();
    Some(match item.kind {
        MenuKind::Separator => ksni::MenuItem::Separator,
        MenuKind::Submenu => {
            if depth >= 4 {
                return None;
            }
            SubMenu {
                label: item.label.clone(),
                enabled: item.enabled,
                icon_name: item.icon.clone(),
                submenu: items(ext, &item.items, depth + 1),
                ..Default::default()
            }
            .into()
        }
        MenuKind::Check => {
            let next = !item.checked;
            CheckmarkItem {
                label: item.label.clone(),
                enabled: item.enabled,
                checked: item.checked,
                icon_name: item.icon.clone(),
                activate: Box::new(move |tray: &mut ZestBayTray| push(tray, &owner, &id, Some(next))),
                ..Default::default()
            }
            .into()
        }
        MenuKind::Item | MenuKind::Radio => StandardItem {
            label: item.label.clone(),
            enabled: item.enabled,
            icon_name: item.icon.clone(),
            activate: Box::new(move |tray: &mut ZestBayTray| push(tray, &owner, &id, None)),
            ..Default::default()
        }
        .into(),
    })
}

pub(super) fn items(ext: &str, list: &[MenuItem], depth: usize) -> Vec<ksni::MenuItem<ZestBayTray>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < list.len() {
        let item = &list[i];
        if item.kind == MenuKind::Radio {
            let end = list[i..]
                .iter()
                .position(|r| r.kind != MenuKind::Radio || r.group != item.group)
                .map_or(list.len(), |n| i + n);
            out.push(radio_group(ext, &list[i..end]));
            i = end;
            continue;
        }
        out.extend(one(ext, item, depth));
        i += 1;
    }
    out
}

impl ZestBayTray {
    pub(super) fn add_extension_section(&self, out: &mut Vec<ksni::MenuItem<Self>>) {
        let menus = self.state.extension_menus.lock().unwrap_or_else(|e| e.into_inner()).clone();
        if menus.is_empty() {
            return;
        }
        out.push(ksni::MenuItem::Separator);
        for menu in menus {
            if menu.inline {
                out.extend(items(&menu.ext, &menu.items, 0));
            } else {
                out.push(
                    SubMenu {
                        label: menu.title.clone(),
                        icon_name: "extension".into(),
                        submenu: items(&menu.ext, &menu.items, 1),
                        ..Default::default()
                    }
                    .into(),
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, kind: MenuKind, group: &str, checked: bool) -> MenuItem {
        MenuItem { id: id.into(), label: id.into(), kind, group: group.into(), checked, ..MenuItem::default() }
    }

    #[test]
    fn radios_in_a_row_become_one_group() {
        let list = vec![
            item("a", MenuKind::Radio, "g", false),
            item("b", MenuKind::Radio, "g", true),
            item("c", MenuKind::Radio, "h", false),
            item("", MenuKind::Separator, "", false),
            item("d", MenuKind::Check, "", true),
            item("e", MenuKind::Item, "", false),
        ];
        let built = items("x", &list, 0);
        assert_eq!(built.len(), 5);
        match &built[0] {
            ksni::MenuItem::RadioGroup(g) => {
                assert_eq!(g.options.len(), 2);
                assert_eq!(g.selected, 1);
            }
            _ => panic!("expected a radio group"),
        }
        match &built[1] {
            ksni::MenuItem::RadioGroup(g) => assert_eq!(g.selected, 1),
            _ => panic!("expected a radio group"),
        }
        assert!(matches!(built[2], ksni::MenuItem::Separator));
        assert!(matches!(built[3], ksni::MenuItem::Checkmark(_)));
        assert!(matches!(built[4], ksni::MenuItem::Standard(_)));
    }

    #[test]
    fn submenus_nest_only_so_deep() {
        let mut deep = item("leaf", MenuKind::Item, "", false);
        for n in 0..8 {
            deep = MenuItem { id: format!("s{n}"), label: "S".into(), kind: MenuKind::Submenu, items: vec![deep], ..MenuItem::default() };
        }
        let built = items("x", &[deep], 0);
        assert_eq!(built.len(), 1);
    }
}
