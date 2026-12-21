use super::*;

mod setters;
mod themes;

use setters::PrefOutcome;

impl AppController {
    pub fn get_preferences_json(self: Pin<&mut Self>) -> String {
        let json = serde_json::to_string(&self.rust().prefs).unwrap_or_default();
        String::from(&json)
    }

    pub fn set_preference(mut self: Pin<&mut Self>, key: String, value: String) {
        let key_str: String = key.to_string();
        let val_str: String = value.to_string();

        match self.as_mut().pref_apply(&key_str, &val_str) {
            Some(PrefOutcome::Handled) => {}
            Some(PrefOutcome::Rejected) => return,
            None => {
                log::warn!("Unknown preference key: {}", key_str);
                return;
            }
        }

        log::info!("Preference updated: {} = {}", key_str, val_str);
        save_preferences(&self.rust().prefs);
    }

    pub fn set_hw_volume_hidden(mut self: Pin<&mut Self>, layout_key: String, hidden: bool) {
        let key = layout_key.to_string();
        let list = &mut self.as_mut().rust_mut().prefs.hidden_hw_volume;
        list.retain(|k| *k != key);
        if hidden {
            list.push(key);
        }
        save_preferences(&self.rust().prefs);
        self.as_mut().graph_changed();
    }

    pub fn reset_preferences(mut self: Pin<&mut Self>) {
        if self.rust().prefs.remember_hw_volume {
            self.as_mut().apply_hw_memory(false);
        }
        self.as_mut().rust_mut().prefs = Preferences::default();
        save_preferences(&self.rust().prefs);
        crate::plugin::ALIGN_LATENCY.store(true, std::sync::atomic::Ordering::Relaxed);
        crate::pipewire::GUARD_QUANTUM.store(true, std::sync::atomic::Ordering::Relaxed);
        crate::plugin::PASSIVE_EFFECTS.store(false, std::sync::atomic::Ordering::Relaxed);
        self.as_mut().apply_plugin_recovery();
        let exclusive = self.rust().prefs.patchbay_exclusive;
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.exclusive = exclusive;
        }
        self.as_mut().set_patchbay_exclusive(exclusive);
        let hide_unnamed = self.rust().prefs.hide_unnamed_nodes;
        if let Some(ref mut patchbay) = self.as_mut().rust_mut().patchbay {
            patchbay.hide_unnamed = hide_unnamed;
        }
        crate::pipewire::HIDE_UNNAMED_NODES
            .store(hide_unnamed, std::sync::atomic::Ordering::Relaxed);
        let media_names = self.rust().prefs.media_names;
        self.as_mut().apply_media_names(media_names);
        self.as_mut().restart_osc();
        self.as_mut().refresh_shortcuts();
        crate::tray::set_reverse_scroll(self.rust().prefs.tray_scroll_reverse);
        crate::osd::set_enabled(self.rust().prefs.volume_osd);
        self.as_mut().sync_volume_tray();
        if crate::plugin::paths::config() != self.rust().prefs.plugin_paths {
            self.as_mut().plugin_paths_changed();
        }
        log::info!("Preferences reset to defaults");
    }

    fn apply_media_names(self: Pin<&mut Self>, enabled: bool) {
        let was = crate::pipewire::ENABLE_MEDIA_NAMES
            .swap(enabled, std::sync::atomic::Ordering::Relaxed);
        if was != enabled
            && let Some(ref tx) = self.rust().cmd_tx
        {
            let _ = tx.send(PwCommand::SetMediaNames { enabled });
        }
    }

    pub fn get_poll_interval_ms(self: Pin<&mut Self>) -> i32 {
        self.rust().prefs.poll_interval_ms as i32
    }
}

pub(super) const PALETTES: &[&str] = &["zest", "catppuccin", "gruvbox", "nord", "solarized"];

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub(super) struct Preferences {
    #[serde(default = "Preferences::default_rule_settle_ms")]
    pub rule_settle_ms: u64,

    #[serde(default = "Preferences::default_params_persist_ms")]
    pub params_persist_ms: u64,

    #[serde(default = "Preferences::default_links_persist_ms")]
    pub links_persist_ms: u64,

    #[serde(default = "Preferences::default_poll_interval_ms")]
    pub poll_interval_ms: u64,

    #[serde(default = "Preferences::default_auto_learn_rules")]
    pub auto_learn_rules: bool,

    #[serde(default = "Preferences::default_start_minimized")]
    pub start_minimized: bool,

    #[serde(default = "Preferences::default_close_to_tray")]
    pub close_to_tray: bool,

    #[serde(default = "Preferences::default_pw_tick_interval_ms")]
    pub pw_tick_interval_ms: u64,

    #[serde(default = "Preferences::default_pw_operation_cooldown_ms")]
    pub pw_operation_cooldown_ms: u64,

    #[serde(default = "Preferences::default_patchbay_exclusive")]
    pub patchbay_exclusive: bool,

    #[serde(default = "Preferences::default_theme")]
    pub theme: String,

    #[serde(default = "Preferences::default_snap_gap_px")]
    pub snap_gap_px: u32,

    #[serde(default = "Preferences::default_snap_to_grid")]
    pub snap_to_grid: bool,

    #[serde(default = "Preferences::default_grid_size_px")]
    pub grid_size_px: u32,

    #[serde(default = "Preferences::default_node_spacing_px")]
    pub node_spacing_px: u32,

    #[serde(default = "Preferences::default_card_row_px")]
    pub card_row_px: u32,

    #[serde(default = "Preferences::default_node_max_width_px")]
    pub node_max_width_px: u32,

    #[serde(default = "Preferences::default_plugin_recovery")]
    pub plugin_recovery: String,

    #[serde(default = "Preferences::default_wheel_mode")]
    pub wheel_mode: String,

    #[serde(default = "Preferences::default_drag_action")]
    pub drag_action: String,

    #[serde(default = "Preferences::default_wire_style")]
    pub wire_style: String,

    #[serde(default = "Preferences::default_flow")]
    pub flow: bool,

    #[serde(default = "Preferences::default_flow_style")]
    pub flow_style: String,

    #[serde(default = "Preferences::default_meter_speed")]
    pub meter_speed: String,

    #[serde(default)]
    pub gradient_wires: bool,
    #[serde(default = "Preferences::default_renderer")]
    pub renderer: String,
    #[serde(default = "Preferences::default_smooth_edges")]
    pub smooth_edges: bool,

    #[serde(default)]
    pub column_wrap: u32,

    #[serde(default = "Preferences::default_palette")]
    pub palette: String,

    #[serde(default = "Preferences::default_align_latency")]
    pub align_latency: bool,

    #[serde(default = "Preferences::default_guard_quantum")]
    pub guard_quantum: bool,

    #[serde(default)]
    pub passive_plugins: bool,

    #[serde(default = "Preferences::default_hide_unnamed_nodes")]
    pub hide_unnamed_nodes: bool,

    #[serde(default)]
    pub media_names: bool,

    #[serde(default)]
    pub osc_enabled: bool,

    #[serde(default = "Preferences::default_osc_port")]
    pub osc_port: u16,

    #[serde(default)]
    pub osc_listen_all: bool,

    #[serde(default)]
    pub hidden_hw_volume: Vec<String>,

    #[serde(default)]
    pub plugin_paths: crate::plugin::paths::PluginPaths,

    #[serde(default)]
    pub volume_shortcuts: bool,

    #[serde(default = "Preferences::default_volume_step_percent")]
    pub volume_step_percent: u32,

    #[serde(default)]
    pub tray_scroll_reverse: bool,

    #[serde(default = "Preferences::default_volume_osd")]
    pub volume_osd: bool,

    #[serde(default)]
    pub volume_in_db: bool,

    #[serde(default = "Preferences::default_volume_step_db")]
    pub volume_step_db: u32,

    #[serde(default)]
    pub remember_hw_volume: bool,
}

impl Preferences {
    pub(super) fn default_rule_settle_ms() -> u64 {
        500
    }
    pub(super) fn default_params_persist_ms() -> u64 {
        1000
    }
    pub(super) fn default_links_persist_ms() -> u64 {
        2000
    }
    pub(super) fn default_poll_interval_ms() -> u64 {
        100
    }
    pub(super) fn default_auto_learn_rules() -> bool {
        true
    }
    pub(super) fn default_start_minimized() -> bool {
        false
    }
    pub(super) fn default_close_to_tray() -> bool {
        false
    }
    pub(super) fn default_pw_tick_interval_ms() -> u64 {
        10
    }
    pub(super) fn default_pw_operation_cooldown_ms() -> u64 {
        50
    }
    pub(super) fn default_patchbay_exclusive() -> bool {
        true
    }
    pub(super) fn default_theme() -> String {
        "system".to_string()
    }
    pub(super) fn default_snap_gap_px() -> u32 {
        10
    }
    pub(super) fn default_grid_size_px() -> u32 {
        24
    }
    pub(super) fn default_snap_to_grid() -> bool {
        true
    }
    pub(super) fn default_node_spacing_px() -> u32 {
        20
    }
    pub(super) fn default_card_row_px() -> u32 {
        22
    }
    pub(super) fn default_node_max_width_px() -> u32 {
        320
    }
    pub(super) fn default_drag_action() -> String {
        "pan".to_string()
    }
    pub(super) fn default_wheel_mode() -> String {
        "zoom".to_string()
    }
    pub(super) fn default_plugin_recovery() -> String {
        "silent".to_string()
    }
    pub(super) fn default_flow() -> bool {
        false
    }
    pub(super) fn default_flow_style() -> String {
        "plasma".to_string()
    }
    pub(super) fn default_meter_speed() -> String {
        "slow".to_string()
    }
    pub(super) fn default_wire_style() -> String {
        "bezier".to_string()
    }
    pub(super) fn default_palette() -> String {
        "zest".to_string()
    }
    pub(super) fn default_align_latency() -> bool {
        true
    }
    pub(super) fn default_guard_quantum() -> bool {
        true
    }
    pub(super) fn default_hide_unnamed_nodes() -> bool {
        true
    }
    pub(super) fn default_osc_port() -> u16 {
        crate::osc::DEFAULT_PORT
    }
    pub(super) fn default_volume_step_percent() -> u32 {
        5
    }
    pub(super) fn default_volume_step_db() -> u32 {
        2
    }
    pub(super) fn default_renderer() -> String {
        "gpu".to_string()
    }

    pub(super) fn default_smooth_edges() -> bool {
        true
    }

    pub(super) fn default_volume_osd() -> bool {
        true
    }
}

impl Default for Preferences {
    fn default() -> Self {
        Self {
            rule_settle_ms: Self::default_rule_settle_ms(),
            params_persist_ms: Self::default_params_persist_ms(),
            links_persist_ms: Self::default_links_persist_ms(),
            poll_interval_ms: Self::default_poll_interval_ms(),
            auto_learn_rules: Self::default_auto_learn_rules(),
            start_minimized: Self::default_start_minimized(),
            close_to_tray: Self::default_close_to_tray(),
            pw_tick_interval_ms: Self::default_pw_tick_interval_ms(),
            pw_operation_cooldown_ms: Self::default_pw_operation_cooldown_ms(),
            patchbay_exclusive: Self::default_patchbay_exclusive(),
            theme: Self::default_theme(),
            snap_gap_px: Self::default_snap_gap_px(),
            snap_to_grid: Self::default_snap_to_grid(),
            grid_size_px: Self::default_grid_size_px(),
            node_spacing_px: Self::default_node_spacing_px(),
            card_row_px: Self::default_card_row_px(),
            node_max_width_px: Self::default_node_max_width_px(),
            plugin_recovery: Self::default_plugin_recovery(),
            wheel_mode: Self::default_wheel_mode(),
            drag_action: Self::default_drag_action(),
            wire_style: Self::default_wire_style(),
            flow: Self::default_flow(),
            flow_style: Self::default_flow_style(),
            meter_speed: Self::default_meter_speed(),
            gradient_wires: false,
            renderer: Self::default_renderer(),
            smooth_edges: Self::default_smooth_edges(),
            column_wrap: 0,
            palette: Self::default_palette(),
            align_latency: Self::default_align_latency(),
            guard_quantum: Self::default_guard_quantum(),
            passive_plugins: false,
            hide_unnamed_nodes: Self::default_hide_unnamed_nodes(),
            media_names: false,
            osc_enabled: false,
            osc_port: Self::default_osc_port(),
            osc_listen_all: false,
            hidden_hw_volume: Vec::new(),
            plugin_paths: crate::plugin::paths::PluginPaths::default(),
            volume_shortcuts: false,
            volume_step_percent: Self::default_volume_step_percent(),
            tray_scroll_reverse: false,
            volume_osd: Self::default_volume_osd(),
            volume_in_db: false,
            volume_step_db: Self::default_volume_step_db(),
            remember_hw_volume: false,
        }
    }
}

pub fn draws_on_cpu() -> bool {
    load_preferences().renderer == "cpu"
}

pub fn smooth_edges() -> bool {
    load_preferences().smooth_edges
}

pub(super) fn load_preferences() -> Preferences {
    load_config::<Preferences>("preferences.json")
        .ok()
        .flatten()
        .unwrap_or_default()
}

pub(super) fn save_preferences(prefs: &Preferences) {
    let json = serde_json::to_string_pretty(prefs).unwrap_or_default();
    if write_config("preferences.json", json.as_bytes(), false) {
        log::debug!("save_preferences: written");
    }
}
