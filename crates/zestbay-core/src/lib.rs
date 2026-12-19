#![allow(clippy::new_without_default)]

pub mod clap;
pub mod ladspa;
pub mod lv2;
pub mod midi;
pub mod pipewire;
pub mod plugin;
pub mod session;
pub mod tempo;
pub mod ui_bridge;
pub mod vst2;
pub mod vst3;
pub mod wake;

pub const RENDERER_ENV: &str = "ICED_BACKEND";

pub fn exit_now(code: i32) -> ! {
    use std::io::Write;
    log::logger().flush();
    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
    unsafe { libc::_exit(code) }
}
