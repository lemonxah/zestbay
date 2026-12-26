pub mod filter;
pub mod filters;
pub mod host_process;
pub mod cpu_stats;
pub mod manager;
pub mod signal;

pub use manager::PluginManager;
pub use zest_host::plugin::{clamp_to_range, library_problem, paths, sandbox, scan, types};
pub use types::*;

use std::sync::atomic::AtomicBool;

pub static PASSIVE_EFFECTS: AtomicBool = AtomicBool::new(false);

pub static ALIGN_LATENCY: AtomicBool = AtomicBool::new(true);

pub static HOLD_AFTER_CRASH: AtomicBool = AtomicBool::new(false);
