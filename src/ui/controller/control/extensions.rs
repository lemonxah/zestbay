use super::*;
use crate::control::ConnId;
use crate::extensions::events::Snapshot;
use zestbay_ctl::{ActionDef, Card, CardPart, CardPartKind, MenuItem, MenuKind, NodeMenuItem, Switch};

const MAX_MENU_ITEMS: usize = 200;
const MAX_NODE_ITEMS: usize = 50;
const MAX_ACTIONS: usize = 100;
const MAX_CARDS: usize = 300;
const MAX_CARD_PARTS: usize = 6;
const MAX_CARD_ROWS: usize = 12;
const MAX_CARD_TEXT: usize = 200;
const CARD_WIDTHS: std::ops::RangeInclusive<u32> = 120..=800;
const SAY_HELLO: &str = "Send hello with your extension id first.";

fn count(items: &[MenuItem]) -> usize {
    items.iter().map(|i| 1 + count(&i.items)).sum()
}

fn check_menu(items: &[MenuItem]) -> Result<(), String> {
    for item in items {
        match item.kind {
            MenuKind::Separator => {}
            MenuKind::Submenu => {
                if item.label.trim().is_empty() {
                    return Err("A submenu needs a label.".into());
                }
                check_menu(&item.items)?;
            }
            _ => {
                if item.id.is_empty() || item.label.trim().is_empty() {
                    return Err("Every menu item needs an id and a label.".into());
                }
            }
        }
    }
    Ok(())
}

fn check_actions(actions: &[ActionDef]) -> Result<(), String> {
    let mut seen = std::collections::HashSet::new();
    for a in actions {
        if !crate::extensions::manifest::valid_id(&a.id) {
            return Err(format!("\"{}\" is not a valid action id: use letters, digits, - and _", a.id));
        }
        if !seen.insert(a.id.as_str()) {
            return Err(format!("The action \"{}\" is listed twice.", a.id));
        }
    }
    Ok(())
}

fn check_part(part: &CardPart) -> Result<(), String> {
    if part.label.trim().is_empty() && part.icon.is_empty() {
        return Err("Every button and text on a card needs a label or an icon.".into());
    }
    if part.kind == CardPartKind::Button && part.id.is_empty() && part.action.is_none() {
        return Err(format!("The card button \"{}\" needs an id or an action.", part.label));
    }
    if [&part.id, &part.label, &part.tip].iter().any(|t| t.chars().count() > MAX_CARD_TEXT) {
        return Err(format!("Texts on a card can have at most {MAX_CARD_TEXT} characters."));
    }
    Ok(())
}

fn check_card(card: &Card) -> Result<(), String> {
    if card.subgraph.is_none() && card.node.is_none() && card.nodes.is_empty() {
        return Err("Every card needs a subgraph, a node or nodes: which cards it is for.".into());
    }
    if card.width.is_some_and(|w| !CARD_WIDTHS.contains(&w)) {
        return Err(format!("A card's width must be from {} to {}.", CARD_WIDTHS.start(), CARD_WIDTHS.end()));
    }
    if card.rows.len() > MAX_CARD_ROWS {
        return Err(format!("A card can have at most {MAX_CARD_ROWS} rows."));
    }
    let footer = card.footer.iter();
    if [&card.header, &card.center].into_iter().chain(&card.rows).chain(footer).any(|p| p.len() > MAX_CARD_PARTS) {
        return Err(format!("Each place on a card can have at most {MAX_CARD_PARTS} buttons and texts."));
    }
    let badge = card.badge.iter().map(|b| &b.text);
    let names = card.title.iter().chain(&card.inputs).chain(&card.outputs).chain(badge).chain([&card.click]);
    if names.into_iter().any(|t| t.chars().count() > MAX_CARD_TEXT) {
        return Err(format!("Texts on a card can have at most {MAX_CARD_TEXT} characters."));
    }
    card.parts().try_for_each(check_part)
}

impl AppController {
    pub(super) fn control_subscribe(&self, conn: ConnId, events: Vec<String>) -> Reply {
        let server = self.rust().control.as_ref().ok_or("The control socket is not open.")?;
        if !server.subscribe(conn, events.clone()) {
            return Err("The connection closed.".into());
        }
        Ok((json!({ "events": events }), false))
    }

    pub(super) fn control_hello(mut self: Pin<&mut Self>, conn: ConnId, id: &str, protocol: u32) -> Reply {
        let (live, data) = {
            let mut rust = self.as_mut().rust_mut();
            let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
            let live = ext.hello(conn, id, protocol)?;
            let data = ext.data_dir_for(&live.id);
            (live, data)
        };
        log::info!(
            "Extension {}: connected{}",
            live.id,
            if live.managed { "" } else { " (not installed; started outside ZestBay)" }
        );
        self.as_mut().extension_contributions_changed();
        Ok((
            json!({
                "extension": live.id,
                "name": live.name,
                "control": live.control,
                "protocol": zestbay_ctl::ext::PROTOCOL,
                "version": env!("CARGO_PKG_VERSION"),
                "features": zestbay_ctl::ext::FEATURES,
                "data": data.to_string_lossy(),
            }),
            false,
        ))
    }

    pub(super) fn control_extension_menu(
        mut self: Pin<&mut Self>,
        conn: ConnId,
        items: Vec<MenuItem>,
        inline: bool,
    ) -> Reply {
        let n = count(&items);
        if n > MAX_MENU_ITEMS {
            return Err(format!("A tray menu can have at most {MAX_MENU_ITEMS} items."));
        }
        check_menu(&items)?;
        {
            let mut rust = self.as_mut().rust_mut();
            let live = rust.extensions.as_mut().and_then(|e| e.live_by_conn_mut(conn)).ok_or(SAY_HELLO)?;
            live.menu = items;
            live.inline = inline;
        }
        self.as_mut().extension_contributions_changed();
        Ok((json!({ "items": n }), false))
    }

    pub(super) fn control_extension_node_menu(mut self: Pin<&mut Self>, conn: ConnId, items: Vec<NodeMenuItem>) -> Reply {
        if items.len() > MAX_NODE_ITEMS {
            return Err(format!("At most {MAX_NODE_ITEMS} node menu items."));
        }
        if items.iter().any(|i| i.id.is_empty() || i.label.trim().is_empty()) {
            return Err("Every node menu item needs an id and a label.".into());
        }
        let n = items.len();
        {
            let mut rust = self.as_mut().rust_mut();
            let live = rust.extensions.as_mut().and_then(|e| e.live_by_conn_mut(conn)).ok_or(SAY_HELLO)?;
            live.node_menu = items;
        }
        self.as_mut().extension_contributions_changed();
        Ok((json!({ "items": n }), false))
    }

    pub(super) fn control_extension_actions(mut self: Pin<&mut Self>, conn: ConnId, actions: Vec<ActionDef>) -> Reply {
        if actions.len() > MAX_ACTIONS {
            return Err(format!("At most {MAX_ACTIONS} actions."));
        }
        check_actions(&actions)?;
        let n = actions.len();
        {
            let mut rust = self.as_mut().rust_mut();
            let live = rust.extensions.as_mut().and_then(|e| e.live_by_conn_mut(conn)).ok_or(SAY_HELLO)?;
            live.actions = actions;
        }
        self.as_mut().extension_contributions_changed();
        Ok((json!({ "actions": n }), false))
    }

    pub(super) fn control_extension_cards(mut self: Pin<&mut Self>, conn: ConnId, cards: Vec<Card>) -> Reply {
        if cards.len() > MAX_CARDS {
            return Err(format!("At most {MAX_CARDS} cards."));
        }
        cards.iter().try_for_each(check_card)?;
        let n = cards.len();
        let changed = {
            let mut rust = self.as_mut().rust_mut();
            let live = rust.extensions.as_mut().and_then(|e| e.live_by_conn_mut(conn)).ok_or(SAY_HELLO)?;
            let changed = live.cards != cards;
            live.cards = cards;
            changed
        };
        if changed {
            self.as_mut().extensions_changed();
        }
        Ok((json!({ "cards": n }), false))
    }

    pub(super) fn control_extensions(mut self: Pin<&mut Self>) -> Reply {
        let mut rust = self.as_mut().rust_mut();
        let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
        ext.rescan();
        Ok((ext.list_json(), false))
    }

    pub(super) fn control_extension_set(mut self: Pin<&mut Self>, query: &str, state: Switch) -> Reply {
        let (id, on) = {
            let ext = self.rust().extensions.as_ref().ok_or("ZestBay is still starting up.")?;
            let id = ext.resolve(query)?;
            let on = state.apply(ext.enabled.contains(&id));
            (id, on)
        };
        let entry = self.as_mut().switch_extension(&id, on)?;
        Ok((entry, false))
    }

    pub(super) fn control_extension_restart(mut self: Pin<&mut Self>, query: &str) -> Reply {
        let id = {
            let ext = self.rust().extensions.as_ref().ok_or("ZestBay is still starting up.")?;
            ext.resolve(query)?
        };
        let entry = self.as_mut().restart_extension_now(&id)?;
        Ok((entry, false))
    }

    pub(super) fn control_extension_run(&self, query: &str, action: &str) -> Reply {
        let (id, name) = self.run_extension_action(query, action)?;
        Ok((json!({ "extension": id, "name": name, "action": action }), false))
    }

    pub(super) fn control_extension_market(mut self: Pin<&mut Self>, query: Option<&str>, refresh: bool) -> Reply {
        let mut rust = self.as_mut().rust_mut();
        let ext = rust.extensions.as_mut().ok_or("ZestBay is still starting up.")?;
        ext.catalog.refresh(refresh);
        Ok((ext.catalog_json(query), false))
    }

    pub(super) fn control_extension_install(mut self: Pin<&mut Self>, id: &str) -> Reply {
        self.as_mut().install_extension_from_catalog(id)?;
        Ok((json!({ "installing": id }), false))
    }

    pub(super) fn control_extension_uninstall(mut self: Pin<&mut Self>, query: &str) -> Reply {
        let id = {
            let ext = self.rust().extensions.as_ref().ok_or("ZestBay is still starting up.")?;
            ext.resolve(query)?
        };
        self.as_mut().uninstall_extension_now(&id)?;
        Ok((json!({ "uninstalled": id }), false))
    }

    pub(super) fn control_notify(&self, conn: ConnId, title: &str, body: &str) -> Reply {
        let title: String = title.trim().chars().take(120).collect();
        let body: String = body.trim().chars().take(600).collect();
        if title.is_empty() {
            return Err("A notification needs a title.".into());
        }
        let from = self.rust().extensions.as_ref().and_then(|e| e.live_by_conn(conn)).map(|l| l.name.clone());
        log::info!("Notification from {}: {title}", from.as_deref().unwrap_or("zbctl"));
        crate::notify::show(title, body);
        Ok((json!({ "shown": true }), false))
    }

    fn extension_snapshot(mut self: Pin<&mut Self>) -> Snapshot {
        let data = |r: Reply| r.map(|(v, _)| v).unwrap_or(Value::Null);
        let nodes = data(self.as_mut().control_nodes());
        let plugins = data(self.control_plugins());
        let subgraphs = data(self.control_subgraphs());
        let links = data(self.control_links());
        let status = data(self.as_mut().control_status());
        Snapshot::new(nodes, plugins, subgraphs, links, status)
    }

    pub(super) fn publish_extension_events(mut self: Pin<&mut Self>) {
        let subscribed = self.rust().control.as_ref().is_some_and(|s| s.has_subscribers());
        let now = std::time::Instant::now();
        {
            let mut rust = self.as_mut().rust_mut();
            let Some(ext) = rust.extensions.as_mut() else {
                return;
            };
            if !subscribed {
                ext.forget_snapshot();
                return;
            }
            if !ext.snapshot_due(now) {
                return;
            }
        }
        let snapshot = self.as_mut().extension_snapshot();
        let events = match self.as_mut().rust_mut().extensions.as_mut() {
            Some(ext) => ext.take_events(snapshot),
            None => return,
        };
        if let Some(server) = self.rust().control.as_ref() {
            for event in &events {
                server.publish(event);
            }
        }
    }

    pub(in crate::ui::controller) fn extension_node_payload(mut self: Pin<&mut Self>, node: &Value) -> Value {
        let default_key = self.default_key();
        let mut out = json!({});
        if let Some(def) = node["subgraphId"].as_str().and_then(|sg| self.rust().subgraphs.find(sg)) {
            out["subgraph"] = self.subgraph_json(def);
        }
        if let (Some(id), Ok(graph)) = (node["id"].as_u64(), self.graph_state())
            && let Some(n) = graph.get_node(id as u32)
        {
            out["node"] = self.node_json(&n, &default_key);
            if let Some(mgr) = self.rust().plugin_manager.as_ref()
                && let Some((pid, info)) = mgr.active_instances().iter().find(|(_, i)| i.pw_node_id == Some(n.id))
            {
                out["plugin"] = self.plugin_json(*pid, info);
            }
        }
        if out["node"].is_null() && out["subgraph"].is_null() {
            out["node"] = json!({ "id": node["id"], "name": node["name"] });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn menus_need_ids_and_labels() {
        let ok = vec![
            MenuItem { id: "a".into(), label: "A".into(), ..MenuItem::default() },
            MenuItem { kind: MenuKind::Separator, ..MenuItem::default() },
            MenuItem {
                label: "More".into(),
                kind: MenuKind::Submenu,
                items: vec![MenuItem { id: "b".into(), label: "B".into(), ..MenuItem::default() }],
                ..MenuItem::default()
            },
        ];
        assert!(check_menu(&ok).is_ok());
        assert_eq!(count(&ok), 4);
        let no_id = vec![MenuItem { label: "A".into(), ..MenuItem::default() }];
        assert!(check_menu(&no_id).is_err());
        let nested_bad = vec![MenuItem {
            label: "More".into(),
            kind: MenuKind::Submenu,
            items: vec![MenuItem { id: "b".into(), ..MenuItem::default() }],
            ..MenuItem::default()
        }];
        assert!(check_menu(&nested_bad).is_err());
    }

    #[test]
    fn cards_need_a_target_and_working_buttons() {
        let card = |json: &str| check_card(&serde_json::from_str(json).unwrap());
        assert!(card(r#"{"subgraph":"a","header":[{"id":"on","label":"ON"}],"rows":[[{"kind":"text","label":"hint"}]]}"#).is_ok());
        assert!(card(r#"{"nodes":["plugin"],"footer":[{"icon":"enter","action":"params"}]}"#).is_ok());
        for bad in [
            r#"{"title":"nowhere"}"#,
            r#"{"node":1,"center":[{"label":"does nothing"}]}"#,
            r#"{"node":1,"center":[{"id":"empty"}]}"#,
            r#"{"node":1,"width":5000}"#,
            r#"{"node":1,"rows":[[],[],[],[],[],[],[],[],[],[],[],[],[]]}"#,
        ] {
            assert!(card(bad).is_err(), "{bad}");
        }
        let crowd = vec![CardPart { id: "x".into(), label: "X".into(), ..CardPart::default() }; MAX_CARD_PARTS + 1];
        assert!(check_card(&Card { nodes: vec![zestbay_ctl::NodeKind::App], footer: Some(crowd), ..Card::default() }).is_err());
        let title = Some("x".repeat(MAX_CARD_TEXT + 1));
        assert!(check_card(&Card { nodes: vec![zestbay_ctl::NodeKind::App], title, ..Card::default() }).is_err());
    }

    #[test]
    fn actions_need_unique_plain_ids() {
        let a = |id: &str| ActionDef { id: id.into(), label: String::new() };
        assert!(check_actions(&[a("next"), a("previous")]).is_ok());
        assert!(check_actions(&[a("next"), a("next")]).is_err());
        assert!(check_actions(&[a("a/b")]).is_err());
        assert!(check_actions(&[a("")]).is_err());
    }
}
