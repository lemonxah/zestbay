mod alignment;
mod alsa_hw;
pub mod clock;
mod listen;
mod manager;
mod mixer;
mod owned;
mod quantum;
pub mod state;
mod types;

use std::sync::atomic::AtomicBool;

pub(crate) use mixer::process_latency_pod;
pub use state::GraphState;
pub use types::*;

pub use manager::{start, start_isolated};

pub static HIDE_UNNAMED_NODES: AtomicBool = AtomicBool::new(true);
pub static GUARD_QUANTUM: AtomicBool = AtomicBool::new(true);
pub static ENABLE_MEDIA_NAMES: AtomicBool = AtomicBool::new(false);
pub static WATCH_CLOCK: AtomicBool = AtomicBool::new(false);
pub static WATCH_GRAPH: AtomicBool = AtomicBool::new(false);
