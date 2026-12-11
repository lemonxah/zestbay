use super::*;
use crate::hw_memory::{self as hwm, HwMemory, Reading};

const SAVE_AFTER: Duration = Duration::from_secs(1);

pub(super) fn load_hw_memory() -> HwMemory {
    let saved = load_config::<hwm::Saved>(hwm::FILE).ok().flatten().unwrap_or_default();
    HwMemory::new(saved)
}

fn hw_key(n: &Node, plugin_manager: Option<&crate::plugin::manager::PluginManager>) -> String {
    if n.name.is_empty() {
        layout_key(n, plugin_manager)
    } else {
        n.name.clone()
    }
}

impl qobject::AppController {
    fn hw_readings(&self) -> Vec<Reading> {
        let mgr = self.rust().plugin_manager.as_ref();
        self.rust()
            .cached_nodes
            .iter()
            .filter_map(|n| {
                let hw = n.hw_volume.as_ref()?;
                Some(Reading {
                    node_id: n.id,
                    key: hw_key(n, mgr),
                    level: hw.level,
                })
            })
            .collect()
    }

    pub(super) fn save_hw_memory(mut self: Pin<&mut Self>) {
        self.as_mut().rust_mut().hw_memory_dirty_since = None;
        let saved = self.rust().hw_memory.saved();
        let json = serde_json::to_string_pretty(saved).unwrap_or_default();
        write_config(hwm::FILE, json.as_bytes(), saved.levels.is_empty());
    }

    pub(super) fn flush_hw_memory(mut self: Pin<&mut Self>) {
        if self.rust().hw_memory_dirty_since.is_some() {
            self.as_mut().save_hw_memory();
        }
    }

    pub(super) fn apply_hw_memory(mut self: Pin<&mut Self>, enabled: bool) {
        if enabled {
            self.as_mut().refresh_cache();
            let readings = self.hw_readings();
            log::info!("Remembering hardware volume for {} device(s)", readings.len());
            self.as_mut().rust_mut().hw_memory.start_fresh(&readings);
            self.as_mut().save_hw_memory();
        } else {
            self.as_mut().flush_hw_memory();
            self.as_mut().rust_mut().hw_memory.stop();
        }
    }

    pub(super) fn release_hw_memory(mut self: Pin<&mut Self>, node_id: u32) {
        self.as_mut().rust_mut().hw_memory.release(node_id);
    }

    pub(super) fn poll_hw_memory(mut self: Pin<&mut Self>) {
        if !self.rust().prefs.remember_hw_volume {
            return;
        }
        let readings = self.hw_readings();
        let now = Instant::now();
        let outcome = self.as_mut().rust_mut().hw_memory.observe(&readings, now);
        if let Some(ref tx) = self.rust().cmd_tx {
            for (node_id, level) in &outcome.sets {
                log::info!(
                    "Putting hardware volume of node {} back to {:.0}%",
                    node_id,
                    level * 100.0
                );
                let _ = tx.send(PwCommand::SetNodeHwVolume {
                    node_id: *node_id,
                    volume: *level,
                });
            }
            for node_id in &outcome.resends {
                log::info!("Sending hardware volume of node {} again", node_id);
                let _ = tx.send(PwCommand::ResendNodeHwVolume { node_id: *node_id });
            }
        }
        if outcome.changed && self.rust().hw_memory_dirty_since.is_none() {
            self.as_mut().rust_mut().hw_memory_dirty_since = Some(now);
        }
        if self
            .rust()
            .hw_memory_dirty_since
            .is_some_and(|since| now.duration_since(since) >= SAVE_AFTER)
        {
            self.as_mut().save_hw_memory();
        }
    }
}
