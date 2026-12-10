use std::os::raw::c_void;
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use vst3::Steinberg::IBStream_::IStreamSeekMode_::*;
use vst3::Steinberg::Linux::*;
use vst3::Steinberg::Vst::*;
use vst3::Steinberg::*;

use crate::plugin::types::*;

mod application;
mod component_handler;
mod memory_stream;
mod run_loop;
mod shared_params;

pub use application::{HostApplication, new_host_application, release_host_application};
pub use component_handler::{
    HostComponentHandler, new_host_component_handler, release_host_component_handler,
};
pub use memory_stream::{
    MemoryStream, new_memory_stream, new_memory_stream_from_data, release_memory_stream,
};
pub use run_loop::{
    HostRunLoop, host_run_loop_add_ref, host_run_loop_release, new_host_run_loop, run_loop_clear,
    run_loop_tick,
};
pub use shared_params::Vst3SharedParams;
