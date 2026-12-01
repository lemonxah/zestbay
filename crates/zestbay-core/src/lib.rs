#![allow(
    clippy::missing_safety_doc,
    clippy::new_without_default,
    clippy::not_unsafe_ptr_arg_deref
)]

pub mod clap;
pub mod ladspa;
pub mod lv2;
pub mod midi;
pub mod pipewire;
pub mod plugin;
pub mod session;
pub mod ui_bridge;
pub mod vst2;
pub mod vst3;

pub fn exit_now(code: i32) -> ! {
    use std::io::Write;
    log::logger().flush();
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    unsafe { libc::_exit(code) }
}
