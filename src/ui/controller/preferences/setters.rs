use super::*;

pub(super) enum PrefOutcome {
    Handled,
    Rejected,
}

impl AppController {
    pub(super) fn pref_apply(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        self.as_mut()
            .pref_set_general(key, val_str)
            .or_else(|| self.as_mut().pref_set_volume(key, val_str))
            .or_else(|| self.as_mut().pref_set_osc(key, val_str))
            .or_else(|| self.as_mut().pref_set_appearance(key, val_str))
            .or_else(|| self.as_mut().pref_set_graph_spacing(key, val_str))
            .or_else(|| self.as_mut().pref_set_graph_display(key, val_str))
            .or_else(|| self.as_mut().pref_set_graph_mouse(key, val_str))
            .or_else(|| self.as_mut().pref_set_timing(key, val_str))
            .or_else(|| self.as_mut().pref_set_advanced(key, val_str))
    }

    fn pref_set_general(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "start_minimized" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.start_minimized = v;
                }
            }
            "close_to_tray" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.close_to_tray = v;
                }
            }
            "auto_learn_rules" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.auto_learn_rules = v;
                }
            }
            "plugin_recovery" => {
                if matches!(val_str, "silent" | "bypass" | "direct") {
                    self.as_mut().rust_mut().prefs.plugin_recovery = val_str.to_string();
                    self.as_mut().apply_plugin_recovery();
                } else {
                    log::warn!("Unknown plugin recovery '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_volume(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "volume_shortcuts" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.volume_shortcuts = v;
                    self.as_mut().refresh_shortcuts();
                }
            }
            "volume_in_db" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.volume_in_db = v;
                    self.as_mut().sync_volume_tray();
                }
            }
            "remember_hw_volume" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    let was = self.rust().prefs.remember_hw_volume;
                    self.as_mut().rust_mut().prefs.remember_hw_volume = v;
                    if v != was {
                        self.as_mut().apply_hw_memory(v);
                    }
                }
            }
            "volume_osd" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.volume_osd = v;
                    crate::osd::set_enabled(v);
                }
            }
            "tray_scroll_reverse" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.tray_scroll_reverse = v;
                    crate::tray::set_reverse_scroll(v);
                }
            }
            "volume_step_percent" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.volume_step_percent = v.clamp(1, 25);
                }
            }
            "volume_step_db" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.volume_step_db = v.clamp(1, 12);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_osc(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "osc_enabled" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.osc_enabled = v;
                    self.as_mut().restart_osc();
                }
            }
            "osc_port" => {
                if let Ok(v) = val_str.parse::<u16>() {
                    self.as_mut().rust_mut().prefs.osc_port = v.max(1024);
                    self.as_mut().restart_osc();
                }
            }
            "osc_listen_all" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.osc_listen_all = v;
                    self.as_mut().restart_osc();
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_appearance(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "theme" => {
                if matches!(val_str, "system" | "dark" | "light") {
                    self.as_mut().rust_mut().prefs.theme = val_str.to_string();
                } else {
                    log::warn!("Unknown theme '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            "palette" => {
                if PALETTES.contains(&val_str)
                    || val_str
                        .strip_prefix("custom:")
                        .is_some_and(crate::theme_css::valid_theme_name)
                {
                    self.as_mut().rust_mut().prefs.palette = val_str.to_string();
                } else {
                    log::warn!("Unknown palette '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_graph_spacing(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "node_spacing_px" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.node_spacing_px = v.clamp(4, 96);
                }
            }
            "column_wrap" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.column_wrap = v.min(40);
                }
            }
            "card_row_px" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.card_row_px = v.clamp(16, 32);
                }
            }
            "node_max_width_px" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.node_max_width_px = v.clamp(160, 640);
                }
            }
            "snap_to_grid" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.snap_to_grid = v;
                }
            }
            "grid_size_px" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.grid_size_px = v.clamp(8, 96);
                }
            }
            "snap_gap_px" => {
                if let Ok(v) = val_str.parse::<u32>() {
                    self.as_mut().rust_mut().prefs.snap_gap_px = v.clamp(0, 200);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_graph_display(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "wire_style" => {
                if matches!(
                    val_str,
                    "bezier" | "straight" | "stepped" | "circuit"
                ) {
                    self.as_mut().rust_mut().prefs.wire_style = val_str.to_string();
                } else {
                    log::warn!("Unknown wire style '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            "flow" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.flow = v;
                }
            }
            "flow_style" => {
                if matches!(val_str, "plasma" | "comets" | "pulse" | "dots") {
                    self.as_mut().rust_mut().prefs.flow_style = val_str.to_string();
                } else {
                    log::warn!("Unknown flow style '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            "meter_speed" => {
                if matches!(val_str, "slow" | "medium" | "smooth") {
                    self.as_mut().rust_mut().prefs.meter_speed = val_str.to_string();
                } else {
                    log::warn!("Unknown meter speed '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            "gradient_wires" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.gradient_wires = v;
                }
            }
            "renderer" => {
                if !matches!(val_str, "gpu" | "cpu") {
                    return Some(PrefOutcome::Rejected);
                }
                self.as_mut().rust_mut().prefs.renderer = val_str.to_string();
            }
            "smooth_edges" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.smooth_edges = v;
                }
            }
            "media_names" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.media_names = v;
                    self.as_mut().apply_media_names(v);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_graph_mouse(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "wheel_mode" => {
                if matches!(val_str, "zoom" | "pan") {
                    self.as_mut().rust_mut().prefs.wheel_mode = val_str.to_string();
                } else {
                    log::warn!("Unknown wheel mode '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            "drag_action" => {
                if matches!(val_str, "pan" | "select") {
                    self.as_mut().rust_mut().prefs.drag_action = val_str.to_string();
                } else {
                    log::warn!("Unknown drag action '{}'", val_str);
                    return Some(PrefOutcome::Rejected);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_timing(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "rule_settle_ms" => {
                if let Ok(v) = val_str.parse::<u64>() {
                    self.as_mut().rust_mut().prefs.rule_settle_ms = v.clamp(0, 10000);
                }
            }
            "poll_interval_ms" => {
                if let Ok(v) = val_str.parse::<u64>() {
                    self.as_mut().rust_mut().prefs.poll_interval_ms = v.clamp(16, 1000);
                }
            }
            "params_persist_ms" => {
                if let Ok(v) = val_str.parse::<u64>() {
                    self.as_mut().rust_mut().prefs.params_persist_ms = v.clamp(100, 30000);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }

    fn pref_set_advanced(mut self: Pin<&mut Self>, key: &str, val_str: &str) -> Option<PrefOutcome> {
        match key {
            "hide_unnamed_nodes" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().toggle_patchbay_hide_unnamed(v);
                }
            }
            "align_latency" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.align_latency = v;
                    crate::plugin::ALIGN_LATENCY.store(v, std::sync::atomic::Ordering::Relaxed);
                }
            }
            "guard_quantum" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.guard_quantum = v;
                    crate::pipewire::GUARD_QUANTUM.store(v, std::sync::atomic::Ordering::Relaxed);
                }
            }
            "passive_plugins" => {
                if let Ok(v) = val_str.parse::<bool>() {
                    self.as_mut().rust_mut().prefs.passive_plugins = v;
                    crate::plugin::PASSIVE_EFFECTS.store(v, std::sync::atomic::Ordering::Relaxed);
                }
            }
            "links_persist_ms" => {
                if let Ok(v) = val_str.parse::<u64>() {
                    self.as_mut().rust_mut().prefs.links_persist_ms = v.clamp(100, 30000);
                }
            }
            "pw_tick_interval_ms" => {
                if let Ok(v) = val_str.parse::<u64>() {
                    self.as_mut().rust_mut().prefs.pw_tick_interval_ms = v.clamp(1, 200);
                }
            }
            "pw_operation_cooldown_ms" => {
                if let Ok(v) = val_str.parse::<u64>() {
                    self.as_mut().rust_mut().prefs.pw_operation_cooldown_ms = v.clamp(10, 1000);
                }
            }
            _ => return None,
        }
        Some(PrefOutcome::Handled)
    }
}
