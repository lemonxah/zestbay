use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use iced::Rectangle;

use super::types::{NodeData, PortPos};
use super::GraphView;
use crate::gui::backend::board::is_audio_row;
use crate::gui::screen::Cx;

pub const METER_FLOOR_DB: f32 = -60.0;
pub const DOCK_BAR_W: f32 = 64.0;
const LEVEL_STEPS: f32 = 400.0;
pub const DOCK_BAR_H: f32 = 3.0;
pub fn meter_hot_frac() -> f32 {
    (-12.0 - METER_FLOOR_DB) / -METER_FLOOR_DB
}

pub fn meter_clip_frac() -> f32 {
    (-3.0 - METER_FLOOR_DB) / -METER_FLOOR_DB
}

pub fn level_fraction(level: f32) -> f32 {
    if level.is_nan() || level <= 0.0 {
        return 0.0;
    }
    let db = 20.0 * level.log10();
    ((db - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
}

pub fn level_mark(levels: &HashMap<u32, Vec<f32>>) -> u64 {
    levels
        .iter()
        .flat_map(|(id, values)| values.iter().enumerate().map(move |(channel, level)| (id, channel, level)))
        .map(|(id, channel, level)| {
            let mut hasher = DefaultHasher::new();
            (id, channel, (level_fraction(*level) * LEVEL_STEPS).round() as u32).hash(&mut hasher);
            hasher.finish()
        })
        .fold(0, u64::wrapping_add)
}

#[derive(Debug, Clone, PartialEq)]
pub struct DockFrame {
    pub meter_id: u32,
    pub meter_key: String,
    pub channel: usize,
    pub node_id: u32,
    pub output: bool,
    pub cx: f32,
    pub cy: f32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MeterFrame {
    pub sx: f32,
    pub sy: f32,
    pub w: f32,
    pub h: f32,
    pub zoom: f32,
    pub alpha: f32,
    pub channels: u32,
    pub rows: Vec<usize>,
}

impl GraphView {
    pub fn meter_rows(&self, node: &NodeData) -> Vec<usize> {
        self.node_layout(node)
            .inputs
            .iter()
            .enumerate()
            .filter(|(_, p)| is_audio_row(p))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn meter_bar_rect(&self, nw: f32, row: usize) -> Rectangle {
        let m = &self.metrics;
        let row_h = m.node_port_row;
        let h = (row_h * 0.32).round().max(4.0);
        let x0 = m.node_pad_x + 14.0;
        let x1 = nw - m.node_pad_x;
        Rectangle {
            x: x0,
            y: m.node_header + m.node_ports_top + row as f32 * row_h + (row_h - h) / 2.0,
            width: x1 - x0,
            height: h,
        }
    }

    pub fn is_snap_internal(&self, from: &PortPos, to: &PortPos) -> bool {
        (from.alias || to.alias) && from.cx == to.cx && from.cy == to.cy
    }

    pub fn dock_bar_rect(&self, cx: f32, cy: f32, output: bool) -> Rectangle {
        let m = &self.metrics;
        Rectangle {
            x: if output { cx - m.node_pad_x - DOCK_BAR_W } else { cx + m.node_pad_x },
            y: cy + m.node_port_row / 2.0 - DOCK_BAR_H - 2.0,
            width: DOCK_BAR_W,
            height: DOCK_BAR_H,
        }
    }

    pub fn remove_meters_on(&mut self, node_id: u32, cx: &mut Cx) {
        let keys = self.meters_snapped_on(node_id);
        cx.ctl().desk(move |desk, ctl| desk.remove_meters(&keys, ctl));
    }

    pub fn meters_snapped_on(&self, node_id: u32) -> Vec<String> {
        let mut keys: Vec<String> = Vec::new();
        for f in self.dock_bar_frames.values() {
            if f.node_id == node_id && !keys.contains(&f.meter_key) {
                keys.push(f.meter_key.clone());
            }
        }
        keys
    }

    pub fn unsnap_meters_on(&mut self, node_id: u32, cx: &mut Cx) {
        let keys = self.meters_snapped_on(node_id);
        cx.ctl().desk(move |desk, ctl| desk.unsnap_meters(&keys, ctl));
    }

    pub fn add_meter(&mut self, channels: i32, cx: &mut Cx) {
        let at = self.context_canvas_pos.unwrap_or_else(|| self.asked_place());
        cx.ctl().desk(move |desk, ctl| desk.add_meter(channels, at, ctl));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_visible_change_of_level_counts() {
        let mark = |a: f32, b: f32| level_mark(&HashMap::from([(1, vec![a, b]), (2, vec![0.0])]));
        assert_eq!(mark(0.5, 0.1), mark(0.500_01, 0.1));
        assert_ne!(mark(0.5, 0.1), mark(0.6, 0.1));
        assert_ne!(mark(0.5, 0.1), mark(0.1, 0.5));
        assert_eq!(level_mark(&HashMap::from([(1, vec![0.5]), (2, vec![0.1])])), level_mark(&HashMap::from([(2, vec![0.1]), (1, vec![0.5])])));
    }

    #[test]
    fn level_fraction_maps_the_db_range() {
        assert_eq!(level_fraction(0.0), 0.0);
        assert!((level_fraction(1.0) - 1.0).abs() < 1e-6);
        assert!((level_fraction(0.001) - 0.0).abs() < 1e-6);
    }
}
