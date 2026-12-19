use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};

use zestbay_core::RENDERER_ENV;

const CPU: &str = "tiny-skia";
const GPU: &str = "";

static CHOSEN_HERE: AtomicBool = AtomicBool::new(false);

pub fn choose() {
    if let Some(forced) = std::env::var_os(RENDERER_ENV) {
        log::info!("Renderer: {RENDERER_ENV} is set to {}", forced.to_string_lossy());
        return;
    }
    CHOSEN_HERE.store(true, Ordering::Relaxed);
    draw_on(crate::ui::controller::draws_on_cpu());
}

fn draw_on(cpu: bool) {
    log::info!("Renderer: {}", if cpu { "CPU" } else { "GPU" });
    unsafe { std::env::set_var(RENDERER_ENV, if cpu { CPU } else { GPU }) };
}

pub fn can_switch() -> bool {
    CHOSEN_HERE.load(Ordering::Relaxed)
}

pub fn switch(cpu: bool) -> bool {
    if !can_switch() || on_cpu() == cpu {
        return false;
    }
    draw_on(cpu);
    true
}

fn names_the_cpu(backends: &str) -> bool {
    matches!(backends.split(',').find(|name| !name.is_empty()), Some("tiny-skia" | "tiny_skia"))
}

pub fn on_cpu() -> bool {
    std::env::var(RENDERER_ENV).is_ok_and(|backends| names_the_cpu(&backends))
}

pub fn forget_choice(command: &mut Command) {
    forget(command, can_switch());
}

fn forget(command: &mut Command, chosen_here: bool) {
    if chosen_here {
        command.env_remove(RENDERER_ENV);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_renderer_named_is_the_one_in_use() {
        assert!(names_the_cpu(CPU));
        assert!(names_the_cpu(",tiny_skia,wgpu"));
        assert!(!names_the_cpu("wgpu,tiny-skia"));
        assert!(!names_the_cpu(GPU));
    }

    #[test]
    fn a_restart_drops_only_the_choice_made_here() {
        let removed = |chosen_here| {
            let mut command = Command::new("zestbay");
            forget(&mut command, chosen_here);
            command.get_envs().any(|(name, value)| name == RENDERER_ENV && value.is_none())
        };
        assert!(!removed(false));
        assert!(removed(true));
    }
}
