use super::*;

impl qobject::AppController {
    fn tray_look_json(&self, n: Option<&Node>, key: &str, mut row: Value) -> Value {
        let icon = self.rust().volumes.icon(key);
        let look = match n {
            Some(n) => self.tray_look(n, key),
            None => icon.look("", false),
        };
        row["style"] = json!(look.style.as_str());
        row["color"] = json!(look.color);
        row["letter"] = json!(icon.letter);
        row
    }

    fn parse_tray_look(look: &zestbay_ctl::TrayLook, mut icon: crate::volume::TrayIcon) -> Result<crate::volume::TrayIcon, String> {
        use crate::tray_icon::{IconStyle, ZEST, parse_color, parse_letter};
        if let Some(text) = look.style.as_deref() {
            icon.style = if text.trim().eq_ignore_ascii_case("auto") {
                None
            } else {
                Some(IconStyle::parse(text).ok_or_else(|| {
                    let names: Vec<&str> = IconStyle::ALL.iter().map(|s| s.as_str()).collect();
                    format!("\"{text}\" is not an icon style. Use auto, {}.", names.join(", "))
                })?)
            };
        }
        if let Some(text) = look.color.as_deref() {
            let color = parse_color(text).ok_or_else(|| {
                let names: Vec<&str> = crate::tray_icon::COLORS.iter().map(|(k, _, _)| *k).collect();
                format!("\"{text}\" is not a colour. Use {} or a hex colour like #3b82f6.", names.join(", "))
            })?;
            icon.color = (color != ZEST).then_some(color);
        }
        if let Some(text) = look.letter.as_deref() {
            let t = text.trim();
            icon.letter = if t.eq_ignore_ascii_case("none") || t.eq_ignore_ascii_case("off") || t.is_empty() {
                None
            } else if t.eq_ignore_ascii_case(crate::volume::AUTO_LETTER) {
                Some(crate::volume::AUTO_LETTER.to_string())
            } else {
                Some(
                    parse_letter(t)
                        .ok_or_else(|| format!("\"{t}\" is not a letter. Use one letter or digit, auto or none."))?
                        .to_string(),
                )
            };
        }
        Ok(icon)
    }

    pub(super) fn control_tray(
        mut self: Pin<&mut Self>,
        node: Option<&str>,
        state: Option<zestbay_ctl::Switch>,
        look: &zestbay_ctl::TrayLook,
    ) -> Reply {
        let available = self.rust().tray_state.is_some();
        let Some(q) = node else {
            let keys = self.rust().volumes.tray.clone();
            let rows: Vec<Value> = keys
                .iter()
                .map(|key| {
                    let n = self.node_by_volume_key(key);
                    let state = n.as_ref().and_then(|n| self.volume_state(n));
                    let row = json!({
                        "key": key,
                        "node": n.as_ref().map(|n| self.volume_name(n)),
                        "id": n.as_ref().map(|n| n.id),
                        "volume": state.map(|s| s.0),
                        "muted": state.map(|s| s.1),
                    });
                    self.tray_look_json(n.as_ref(), key, row)
                })
                .collect();
            return Ok((json!({ "trayAvailable": available, "nodes": rows }), false));
        };
        let graph = self.graph_state()?;
        let n = self.resolve_node(&graph, q)?;
        let key = self.volume_key(&n);
        let current = self.rust().volumes.in_tray(&key);
        let on = match state {
            None => current,
            Some(s) => s.apply(current),
        };
        if on && !current && self.volume_state(&n).is_none() {
            return Err(self.no_volume_reason(&n));
        }
        if !look.is_empty() {
            let icon = Self::parse_tray_look(look, self.rust().volumes.icon(&key))?;
            self.as_mut().update_tray_icon(&key, |i| *i = icon);
        }
        if on != current {
            self.as_mut().set_tray_key(&key, on);
        }
        let row = json!({ "node": self.volume_name(&n), "id": n.id, "key": key, "tray": on, "trayAvailable": available });
        Ok((self.tray_look_json(Some(&n), &key, row), false))
    }
}
