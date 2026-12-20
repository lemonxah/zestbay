use std::time::{Duration, Instant};

use iced::Color;

use super::types::{NodeData, PortData, VolKind};
use super::GraphView;
use crate::gui::screen::Cx;
use crate::gui::widgets;

pub const COLLAPSE_MIN_HIDDEN: usize = 3;
pub const NODE_COLOR_TOKENS: [&str; 8] =
    ["catHardware", "catVirtual", "catSubgraph", "accent", "catApp", "catPlugin", "catMidi", "textDestructive"];
pub const VOLUME_FLUSH: Duration = Duration::from_millis(35);

pub fn title_font() -> iced::Font {
    widgets::sans(widgets::SEMIBOLD)
}

pub fn tag_font() -> iced::Font {
    widgets::mono(widgets::MEDIUM)
}

pub fn port_font() -> iced::Font {
    widgets::MONO
}

pub fn node_title(node: &NodeData) -> String {
    match node.media_name.as_deref() {
        Some(m) if !m.is_empty() => format!("{} \u{2014} {}", node.name, m),
        _ => node.name.clone(),
    }
}

pub fn volume_db_text(level: f32, offset: f32) -> String {
    if level <= 0.001 {
        return "-\u{221e} dB".to_string();
    }
    format!("{:.1} dB", 60.0 * level.log10() + offset)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Category {
    pub color: Color,
    pub glyph: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalVolume {
    pub v: f32,
    pub t: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LocalMute {
    pub m: bool,
    pub t: Instant,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VolumePending {
    pub id: u32,
    pub v: f32,
    pub kind: VolKind,
}

impl GraphView {
    pub fn custom_node_color(&self, node: &NodeData) -> Option<Color> {
        let token = self.node_style(node)?.get("color")?.as_str()?;
        if !NODE_COLOR_TOKENS.contains(&token) {
            return None;
        }
        self.colors.token(token)
    }

    pub fn node_color(&self, node: &NodeData) -> Color {
        self.custom_node_color(node).unwrap_or_else(|| self.node_category(node).color)
    }

    pub fn is_node_bypassed(&self, node: &NodeData) -> bool {
        self.local_bypass_state.get(&node.id).copied().unwrap_or(node.plugin_bypassed == Some(true))
    }

    pub fn is_node_enabled(&self, node: &NodeData) -> bool {
        self.local_enabled_state.get(&node.id).copied().unwrap_or(node.plugin_enabled != Some(false))
    }

    pub fn node_title(&self, node: &NodeData) -> String {
        node_title(node)
    }

    pub fn node_category(&self, node: &NodeData) -> Category {
        let c = &self.colors;
        let kind = node.kind.as_str();
        let cat = |color: Color, glyph: &'static str| Category { color, glyph };
        if node.media_type == "Midi" || node.key().starts_with("MidiBridge:") {
            return cat(c.cat_midi, "din");
        }
        match kind {
            "Plugin" => return cat(c.cat_plugin, "plug"),
            "Subgraph" => return cat(c.cat_subgraph, "subgraph"),
            "SubgraphInput" | "SubgraphOutput" => return cat(c.cat_subgraph, "arrow"),
            "StreamOutput" | "StreamInput" => return cat(c.cat_app, "wave"),
            _ => {}
        }
        if node.media_type == "Video" {
            return cat(c.cat_hardware, "camera");
        }
        if node.is_virtual {
            return cat(c.cat_virtual, if kind == "Source" { "mic" } else { "speaker" });
        }
        match kind {
            "Source" => cat(c.cat_hardware, "mic"),
            "Sink" | "Duplex" => cat(c.cat_hardware, "headphones"),
            _ => cat(c.cat_hardware, "speaker"),
        }
    }

    pub fn signal_color(&self, media_type: &str) -> Color {
        match media_type {
            "Midi" => self.colors.sig_midi,
            "Video" => self.colors.sig_video,
            _ => self.colors.sig_audio,
        }
    }

    pub fn volume_has_db(&self, n: &NodeData) -> bool {
        n.volume_scale.as_deref() != Some("range")
    }

    pub fn volume_in_db(&self, n: &NodeData) -> bool {
        self.volume_db && self.volume_has_db(n)
    }

    pub fn volume_db_offset(&self, n: &NodeData) -> f32 {
        n.volume_db_offset.unwrap_or(0.0)
    }

    pub fn volume_db_text(&self, level: f32, n: &NodeData) -> String {
        volume_db_text(level, self.volume_db_offset(n))
    }

    pub fn step_volume_level(&self, n: &NodeData, kind: VolKind, level: f32, notches: i32) -> f32 {
        if notches == 0 {
            return level;
        }
        let level = level as f64;
        let notches = notches as f64;
        if kind == VolKind::Hw || !self.volume_in_db(n) {
            let pct = self.volume_step_percent.max(1) as f64 / 100.0;
            let stepped = ((level + notches * pct) / pct + 0.5).floor() * pct;
            return stepped.clamp(0.0, 1.0) as f32;
        }
        let floor = -60.0f64;
        let step = self.volume_step_db.max(1) as f64;
        let offset = self.volume_db_offset(n) as f64;
        if level <= 0.0 {
            if notches < 0.0 {
                return 0.0;
            }
            let first = ((floor + offset) / step).ceil() * step;
            return 10f64.powf((first + (notches - 1.0) * step - offset).min(0.0) / 60.0) as f32;
        }
        let db = 60.0 * level.min(1.0).log10() + offset;
        let grid = if notches > 0.0 { (db / step + 1e-9).floor() } else { (db / step - 1e-9).ceil() };
        let target = (grid + notches) * step - offset;
        if target < floor {
            return 0.0;
        }
        10f64.powf(target.min(0.0) / 60.0) as f32
    }

    pub fn current_profile_label(&self, n: &NodeData) -> String {
        let Some(dev) = self.node_device(n) else {
            return String::new();
        };
        dev.profiles
            .iter()
            .find(|p| Some(p.index) == dev.current)
            .map(|p| p.description.clone())
            .unwrap_or_else(|| "Profile\u{2026}".to_string())
    }

    pub fn has_mute_switch(&self, n: &NodeData, kind: VolKind) -> bool {
        kind != VolKind::Hw || n.hw_muted.is_some()
    }

    pub fn node_volume(&self, n: &NodeData, kind: VolKind) -> f32 {
        let dragging = self.volume_drag_node_id == Some(n.id) && self.volume_drag_kind == kind;
        if let Some(local) = self.local_volume.get(&(kind, n.id))
            && (dragging || local.t.elapsed() < Duration::from_millis(1000))
        {
            return local.v;
        }
        match kind {
            VolKind::Hw => n.hw_volume.unwrap_or(0.0),
            VolKind::Pw => n.volume.unwrap_or(0.0),
        }
    }

    pub fn node_muted(&self, n: &NodeData, kind: VolKind) -> bool {
        if let Some(local) = self.local_mute.get(&(kind, n.id))
            && local.t.elapsed() < Duration::from_millis(1000)
        {
            return local.m;
        }
        match kind {
            VolKind::Hw => n.hw_muted == Some(true),
            VolKind::Pw => n.muted == Some(true),
        }
    }

    fn send_volume(&mut self, node_id: u32, v: f32, kind: VolKind, cx: &mut Cx) {
        self.volume_sent_at = Some(Instant::now());
        match kind {
            VolKind::Hw => cx.ctl().set_node_hw_volume(node_id, v as f64),
            VolKind::Pw => cx.ctl().set_node_volume(node_id, v as f64),
        }
    }

    pub fn set_volume(&mut self, node_id: u32, value: f32, force: bool, kind: VolKind, cx: &mut Cx) {
        let v = value.clamp(0.0, 1.0);
        self.local_volume.insert((kind, node_id), LocalVolume { v, t: Instant::now() });
        let stale = self.volume_sent_at.is_none_or(|t| t.elapsed() > Duration::from_millis(30));
        if force || stale {
            self.send_volume(node_id, v, kind, cx);
        } else {
            self.volume_pending = Some(VolumePending { id: node_id, v, kind });
            self.volume_flush_at = Some(Instant::now() + VOLUME_FLUSH);
        }
        self.request_paint();
    }

    pub fn flush_volume(&mut self, cx: &mut Cx) {
        self.volume_flush_at = None;
        if let Some(p) = self.volume_pending.take() {
            self.send_volume(p.id, p.v, p.kind, cx);
        }
    }

    pub fn toggle_mute(&mut self, n: &NodeData, kind: VolKind, cx: &mut Cx) {
        if !self.has_mute_switch(n, kind) {
            return;
        }
        let m = !self.node_muted(n, kind);
        self.local_mute.insert((kind, n.id), LocalMute { m, t: Instant::now() });
        match kind {
            VolKind::Hw => cx.ctl().set_node_hw_mute(n.id, m),
            VolKind::Pw => cx.ctl().set_node_mute(n.id, m),
        }
        self.request_paint();
    }

    pub fn volume_at(&self, n: &NodeData, sx: f32, kind: VolKind) -> f32 {
        let Some(pos) = self.node_positions.get(&n.id).copied() else {
            return self.node_volume(n, kind);
        };
        let vr = self.volume_rects(n, pos.x, pos.y, self.calculate_node_height(n), kind);
        let c = self.to_canvas(sx, 0.0);
        ((c.x - vr.track.x) / vr.track.width).clamp(0.0, 1.0)
    }

    pub fn node_matches_search(&self, node: &NodeData) -> bool {
        if self.search_text.is_empty() {
            return true;
        }
        let q = self.search_text.to_lowercase();
        if node.name.to_lowercase().contains(&q) {
            return true;
        }
        if node.media_name.as_deref().unwrap_or("").to_lowercase().contains(&q) {
            return true;
        }
        self.ports_by_node
            .get(&node.id)
            .is_some_and(|ports| ports.iter().any(|p| p.name.to_lowercase().contains(&q)))
    }

    pub fn port_matches_search(&self, port: &PortData) -> bool {
        !self.search_text.is_empty() && port.name.to_lowercase().contains(&self.search_text.to_lowercase())
    }

    pub fn connect_all_text(&self) -> String {
        let n = self.reach.sources.len();
        if !self.shift_held {
            return format!("Hold Shift to connect all {n} ports");
        }
        let pairs = &self.aim.pairs;
        if pairs.is_empty() {
            return format!("Drop on the first port to connect all {n}");
        }
        let blocked = pairs.iter().filter(|p| p.blocked).count();
        let mut text = if pairs.len() == n {
            format!("Connect all {n} ports")
        } else {
            format!("Connect {} of {n} ports", pairs.len())
        };
        if blocked > 0 {
            text.push_str(&format!(" ({blocked} blocked by rules)"));
        }
        text
    }

    pub fn auto_layout_all_dialog_text(&self) -> String {
        format!(
            "All {} nodes are pinned, and Auto layout never moves pinned nodes. Lay them out anyway? They keep their pin, at their new place. Ctrl+Z undoes it.",
            self.visible_node_count()
        )
    }
}

pub fn subgraph_count_tag(node: &NodeData) -> String {
    let count = node.member_count.unwrap_or(0);
    let missing = node.missing.unwrap_or(0);
    if missing > 0 {
        format!("{}/{}", count as i64 - missing as i64, count)
    } else {
        format!("{count}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn db_text_matches_the_js_format() {
        assert_eq!(volume_db_text(0.0, 0.0), "-\u{221e} dB");
        assert_eq!(volume_db_text(1.0, 0.0), "0.0 dB");
        assert_eq!(volume_db_text(0.1, 0.0), "-60.0 dB");
        assert_eq!(volume_db_text(1.0, 6.0), "6.0 dB");
    }

    #[test]
    fn subgraph_tag_shows_missing_members() {
        let mut n = NodeData { member_count: Some(4), missing: Some(1), ..Default::default() };
        assert_eq!(subgraph_count_tag(&n), "3/4");
        n.missing = None;
        assert_eq!(subgraph_count_tag(&n), "4");
    }
}
