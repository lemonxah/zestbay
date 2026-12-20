use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use zestbay_core::RENDERER_ENV;

const CPU: &str = "tiny-skia";
const GPU: &str = "";

static CHOSEN_HERE: AtomicBool = AtomicBool::new(false);
static FELL_BACK: AtomicBool = AtomicBool::new(false);
static GAVE_UP: AtomicBool = AtomicBool::new(false);

const CARD_LOG: &str = "iced_wgpu::window::compositor";

static CARD: Mutex<Option<Card>> = Mutex::new(None);
static SEEN: Mutex<Option<Vec<Card>>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
pub struct Card {
    pub name: String,
    pub driver: String,
    pub backend: String,
    pub software: bool,
}

impl Card {
    fn from_log(text: &str) -> Option<Self> {
        Self::from_info(text.strip_prefix("Selected: AdapterInfo")?)
    }

    fn all_from_log(text: &str) -> Option<Vec<Self>> {
        let list = text.strip_prefix("Available adapters: ")?;
        Some(list.split("AdapterInfo {").skip(1).filter_map(Self::from_info).collect())
    }

    fn from_info(info: &str) -> Option<Self> {
        let field = |name: &str| {
            let line = info.lines().find_map(|l| l.trim().strip_prefix(name)?.strip_prefix(": "))?;
            Some(line.trim_end_matches(',').trim_matches('"').to_string())
        };
        Some(Self {
            name: field("name")?,
            driver: field("driver").unwrap_or_default(),
            backend: field("backend").unwrap_or_default(),
            software: field("device_type").as_deref() == Some("Cpu"),
        })
    }
}

pub fn card() -> Option<Card> {
    CARD.lock().ok()?.clone()
}

pub fn gpu_missing() -> bool {
    fell_back() || (!asked_for_cpu() && card().is_some_and(|card| card.software))
}

pub fn why_no_gpu() -> Option<String> {
    let seen = SEEN.lock().ok()?;
    seen.as_deref().map(reason)
}

fn reason(seen: &[Card]) -> String {
    match seen.iter().find(|card| !card.software).or(seen.first()) {
        None => "No Vulkan or OpenGL driver was found.".into(),
        Some(card) if card.software => {
            format!("The only graphics driver found, {}, does its drawing on the CPU.", card.name)
        }
        Some(card) => format!("The driver for {} could not draw the window.", card.name),
    }
}

pub fn leave_software_driver() -> bool {
    if !can_switch() || on_cpu() || !card().is_some_and(|card| card.software) {
        return false;
    }
    draw_on(true);
    GAVE_UP.store(true, Ordering::Relaxed);
    FELL_BACK.store(true, Ordering::Relaxed);
    log::warn!("Renderer: {}", why_no_gpu().unwrap_or_default());
    true
}

pub struct CardWatcher<L>(pub L);

impl<L: log::Log> log::Log for CardWatcher<L> {
    fn enabled(&self, metadata: &log::Metadata) -> bool {
        self.0.enabled(metadata)
    }

    fn log(&self, record: &log::Record) {
        if record.target() == CARD_LOG {
            watch(&record.args().to_string());
        }
        self.0.log(record);
    }

    fn flush(&self) {
        self.0.flush();
    }
}

pub fn watch(text: &str) {
    if let Some(seen) = Card::all_from_log(text) {
        if let (Ok(mut known), Ok(mut card)) = (SEEN.lock(), CARD.lock()) {
            *known = Some(seen);
            *card = None;
        }
    } else if let Some(found) = Card::from_log(text)
        && let Ok(mut card) = CARD.lock()
    {
        *card = Some(found);
    }
}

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
    if !can_switch() || asked_for_cpu() == cpu {
        return false;
    }
    FELL_BACK.store(false, Ordering::Relaxed);
    GAVE_UP.store(false, Ordering::Relaxed);
    draw_on(cpu);
    true
}

fn names_the_cpu(backends: &str) -> bool {
    matches!(backends.split(',').find(|name| !name.is_empty()), Some("tiny-skia" | "tiny_skia"))
}

pub fn asked_for_cpu() -> bool {
    !GAVE_UP.load(Ordering::Relaxed) && std::env::var(RENDERER_ENV).is_ok_and(|backends| names_the_cpu(&backends))
}

pub fn fell_back() -> bool {
    FELL_BACK.load(Ordering::Relaxed)
}

pub fn on_cpu() -> bool {
    asked_for_cpu() || fell_back()
}

pub fn is_software(renderer: &crate::gui::Renderer) -> bool {
    matches!(renderer, crate::gui::Renderer::Secondary(_))
}

pub fn found(software: bool) -> bool {
    let fell_back = (software || GAVE_UP.load(Ordering::Relaxed)) && can_switch() && !asked_for_cpu();
    let changed = FELL_BACK.swap(fell_back, Ordering::Relaxed) != fell_back;
    if changed && fell_back {
        let why = why_no_gpu().unwrap_or_default();
        log::warn!("Renderer: the GPU could not start, drawing on the CPU instead. {why}");
    } else if changed {
        log::info!("Renderer: the GPU is back in use");
    }
    changed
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
    fn the_graphics_card_is_read_from_the_log() {
        let text = "Selected: AdapterInfo {\n    name: \"llvmpipe (LLVM 23, 256 bits)\",\n    vendor: 65541,\n    device_type: Cpu,\n    driver: \"llvmpipe\",\n    driver_info: \"Mesa 26\",\n    backend: Vulkan,\n}";
        let card = Card::from_log(text).expect("a card");
        assert_eq!((card.name.as_str(), card.driver.as_str()), ("llvmpipe (LLVM 23, 256 bits)", "llvmpipe"));
        assert!(card.software && card.backend == "Vulkan");
        assert_eq!(Card::from_log("Selected format: Bgra8"), None);
    }

    #[test]
    fn the_reason_for_no_gpu_names_what_was_found() {
        let list = |cards: &[(&str, &str)]| {
            let entry = |(name, kind): &(&str, &str)| {
                format!("    AdapterInfo {{\n        name: \"{name}\",\n        device_type: {kind},\n    }},\n")
            };
            let text = format!("Available adapters: [\n{}]", cards.iter().map(entry).collect::<String>());
            reason(&Card::all_from_log(&text).expect("a list"))
        };
        assert_eq!(list(&[]), "No Vulkan or OpenGL driver was found.");
        assert!(list(&[("llvmpipe", "Cpu")]).contains("found, llvmpipe, does its drawing on the CPU"));
        assert!(list(&[("llvmpipe", "Cpu"), ("Radeon", "IntegratedGpu")]).contains("driver for Radeon could not"));
        assert_eq!(Card::all_from_log("Selected: AdapterInfo {"), None);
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
