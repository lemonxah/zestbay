use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::pin::pin;
use std::sync::atomic::Ordering;
use std::task::{Context, Poll, Waker};

use iced::advanced::renderer::Headless;
use iced::{Event, Point, Size, keyboard, mouse, window};
use iced_runtime::user_interface::{Cache, UserInterface};
use serde_json::{Value, json};

use super::{App, Message, Target};
use crate::gui::graph::GraphEvent;
use crate::gui::main_window;
use crate::gui::screen::Window;
use crate::gui::screens::preferences::Msg;
use crate::gui::theme::PALETTE_IDS;
use crate::gui::widgets;
use crate::ui::controller::demo::{self, Look};

const HOME_ENV: &str = "ZESTBAY_SETTINGS_TEST";
const WINDOW: Size = Size::new(720.0, 6400.0);
const FORMATS: [&str; 5] = ["lv2", "clap", "vst3", "vst2", "ladspa"];
const NOT_IN_THE_WINDOW: [&str; 3] = ["patchbay_exclusive", "hidden_hw_volume", "plugin_paths"];

struct Desk {
    app: App,
    id: window::Id,
    renderer: crate::gui::Renderer,
    cache: Option<Cache>,
}

fn renderer() -> crate::gui::Renderer {
    let mut future = pin!(crate::gui::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Some(renderer)) => renderer,
        _ => panic!("the software renderer could not start"),
    }
}

fn typed(text: &str) -> Event {
    let key = keyboard::Key::Character(text.into());
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers: keyboard::Modifiers::empty(),
        text: Some(text.into()),
        repeat: false,
    })
}

fn name(msg: &Msg) -> String {
    match msg {
        Msg::SliderMoved(spec, _) => format!("slider {}", spec.key),
        Msg::NumberInput(spec, _) => format!("number {}", spec.key),
        Msg::Toggle(key, _) => format!("switch {key}"),
        Msg::PathInput(format, _) => format!("folder field {format}"),
        Msg::StandardPaths(format, _) => format!("standard folders {format}"),
        Msg::NewSessionInput(_) => "session field".into(),
        Msg::Search(_) => "search field".into(),
        other => format!("{other:?}"),
    }
}

impl Desk {
    fn new(home: &Path) -> Self {
        let mut app = App::with_controller(demo::controller(home, &Look { dark: true, palette: "zest", wires: "bezier" }));
        let _ = app.start();
        let id = window::Id::unique();
        app.windows.insert(id, Target::Screen(Window::Preferences));
        app.sizes.insert(id, WINDOW);
        let _ = app.screen_open(Window::Preferences);
        app.ctl().set_plugins_scanning(true);
        Self { app, id, renderer: renderer(), cache: Some(Cache::new()) }
    }

    fn click_everything(&mut self) -> BTreeMap<String, Msg> {
        let mut found = BTreeMap::new();
        let mut ui = UserInterface::build(
            self.app.view(self.id),
            WINDOW,
            self.cache.take().unwrap_or_default(),
            &mut self.renderer,
        );
        for y in (4..WINDOW.height as i32).step_by(14) {
            for x in (20..WINDOW.width as i32).step_by(20) {
                let at = Point::new(x as f32, y as f32);
                let mut messages = Vec::new();
                let _ = ui.update(
                    &[
                        Event::Mouse(mouse::Event::CursorMoved { position: at }),
                        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
                        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
                        typed("1"),
                    ],
                    mouse::Cursor::Available(at),
                    &mut self.renderer,
                    &mut iced::advanced::clipboard::Null,
                    &mut messages,
                );
                for message in messages {
                    if let Message::Preferences(msg) = message
                        && !matches!(msg, Msg::Pointer(_) | Msg::Scrolled(_) | Msg::SliderReleased(_))
                    {
                        found.entry(name(&msg)).or_insert(msg);
                    }
                }
            }
        }
        self.cache = Some(ui.into_cache());
        found
    }

    fn send(&mut self, msg: Msg) {
        let _ = self.app.update(Message::Preferences(msg));
        self.app.controller.take_signals();
    }

    fn prefs(&mut self) -> Value {
        serde_json::from_str(&self.app.ctl().get_preferences_json()).unwrap()
    }

    fn set(&mut self, msg: Msg, key: &str, want: Value) {
        let shown = name(&msg);
        self.send(msg);
        let now = self.prefs();
        assert_eq!(now[key], want, "{shown} did not set {key}");
        self.check_applied(&now, &shown);
        let saved: Value = serde_json::from_str(&std::pin::Pin::new(&mut demo::after_restart()).get_preferences_json()).unwrap();
        assert_eq!(saved, now, "{shown} was not there after a restart");
    }

    fn check_applied(&mut self, p: &Value, after: &str) {
        let g = &self.app.main.graph;
        let used = json!({
            "grid_size_px": g.grid_size as u64,
            "snap_to_grid": g.snap_to_grid,
            "snap_gap_px": g.snap_gap as u64,
            "node_spacing_px": g.node_spacing as u64,
            "card_row_px": g.card_row as u64,
            "node_max_width_px": g.node_max_width as u64,
            "wheel_mode": g.wheel_mode,
            "drag_action": g.drag_action,
            "wire_style": g.wire_style,
            "flow": g.flow,
            "flow_style": g.flow_style.key(),
            "gradient_wires": g.gradient_wires,
            "volume_in_db": g.volume_db,
            "volume_step_percent": g.volume_step_percent,
            "volume_step_db": g.volume_step_db,
            "theme": self.app.theme_mode,
            "palette": self.app.palette,
            "poll_interval_ms": self.app.poll_every.as_millis() as u64,
            "align_latency": crate::plugin::ALIGN_LATENCY.load(Ordering::Relaxed),
            "guard_quantum": crate::pipewire::GUARD_QUANTUM.load(Ordering::Relaxed),
            "passive_plugins": crate::plugin::PASSIVE_EFFECTS.load(Ordering::Relaxed),
            "hide_unnamed_nodes": crate::pipewire::HIDE_UNNAMED_NODES.load(Ordering::Relaxed),
            "media_names": crate::pipewire::ENABLE_MEDIA_NAMES.load(Ordering::Relaxed),
        });
        for (key, value) in used.as_object().unwrap() {
            assert_eq!(*value, p[key], "after {after}: {key} is saved but not in use");
        }
        assert_eq!(crate::plugin::HOLD_AFTER_CRASH.load(Ordering::Relaxed), p["plugin_recovery"] == "bypass");
    }
}

fn choice(msg: &Msg) -> Option<(&'static str, Value)> {
    let pick = |key, values: &[&str], i: usize| Some((key, json!(values[i])));
    match *msg {
        Msg::Recovery(i) => pick("plugin_recovery", &["silent", "bypass", "direct"], i),
        Msg::Theme(i) => pick("theme", &["system", "dark", "light"], i),
        Msg::WireStyle(i) => pick("wire_style", &["bezier", "straight", "stepped", "circuit"], i),
        Msg::Renderer(i) => pick("renderer", &["gpu", "cpu"], i),
        Msg::WheelMode(i) => pick("wheel_mode", &["zoom", "pan"], i),
        Msg::DragAction(i) => pick("drag_action", &["pan", "select"], i),
        Msg::FlowStyle(0) => Some(("flow", json!(false))),
        Msg::FlowStyle(i) => pick("flow_style", &["plasma", "comets", "pulse", "dots"], i - 1),
        Msg::Density(i) => Some(("node_spacing_px", json!([8, 20, 40][i]))),
        Msg::CardDensity(i) => Some(("card_row_px", json!([18, 22, 26][i]))),
        _ => None,
    }
}

#[test]
fn every_setting_in_the_window_works() {
    let home = std::env::temp_dir().join(format!("zestbay-settings-{}", std::process::id()));
    std::fs::create_dir_all(&home).unwrap();
    let result = std::process::Command::new(std::env::current_exe().unwrap())
        .args(["--ignored", "--exact", "gui::app::settings_test::click_every_setting", "--nocapture"])
        .env_clear()
        .env("PATH", &home)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &home)
        .env("DBUS_SESSION_BUS_ADDRESS", format!("unix:path={}/no-bus", home.display()))
        .env(HOME_ENV, &home)
        .current_dir(&home)
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&home);
    let text = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
    let (out, err) = (text(&result.stdout), text(&result.stderr));
    assert!(result.status.success() && out.contains("all settings work"), "{out}\n{err}");
    println!("{out}");
}

#[test]
#[ignore = "started by every_setting_in_the_window_works in a private home"]
fn click_every_setting() {
    let Some(home) = std::env::var_os(HOME_ENV).map(std::path::PathBuf::from) else {
        return;
    };
    let mut desk = Desk::new(&home);
    let mut covered: BTreeSet<String> = BTreeSet::new();
    let mut tried: BTreeSet<String> = BTreeSet::new();
    let mut switches: BTreeMap<&str, Vec<bool>> = BTreeMap::new();
    let mut others: BTreeSet<String> = BTreeSet::new();
    for _ in 0..2 {
        desk.send(Msg::NewSessionInput("x".into()));
        for format in FORMATS {
            desk.send(Msg::PathInput(format.into(), "/x".into()));
        }
        for (label, msg) in desk.click_everything() {
            if let Msg::Toggle(key, on) = msg {
                switches.entry(key).or_default().push(on);
                desk.set(msg, key, json!(on));
                covered.insert(key.into());
            } else if !tried.insert(label.clone()) {
                continue;
            } else if let Msg::SliderMoved(spec, value) = msg {
                desk.set(msg, spec.key, json!(value.round() as u64));
                covered.insert(spec.key.into());
            } else if let Msg::NumberInput(spec, _) = msg {
                for value in [spec.min.max(1024.min(spec.max)), spec.max] {
                    desk.send(Msg::NumberInput(spec, value.to_string()));
                    desk.set(Msg::NumberCommit(spec), spec.key, json!(value));
                }
                covered.insert(spec.key.into());
            } else if let Some((key, want)) = choice(&msg) {
                desk.set(msg, key, want);
                covered.insert(key.into());
            } else {
                others.insert(label);
            }
        }
    }
    for id in PALETTE_IDS {
        desk.set(Msg::SetPalette(id.into()), "palette", json!(id));
    }
    covered.insert("palette".into());
    for (key, seen) in &switches {
        assert!(seen.len() >= 2 && seen.windows(2).all(|w| w[0] != w[1]), "the {key} switch does not follow its setting: {seen:?}");
    }
    let all: BTreeSet<String> = desk.prefs().as_object().unwrap().keys().cloned().collect();
    let missing: Vec<&String> = all.iter().filter(|k| !covered.contains(*k) && !NOT_IN_THE_WINDOW.contains(&k.as_str())).collect();
    println!("settings changed by clicking: {} {covered:?}", covered.len());
    println!("other controls reached: {others:?}");
    assert!(missing.is_empty(), "no control in the window changes {missing:?}");
    let count = |what: &str| tried.iter().filter(|t| t.starts_with(what)).count();
    for (what, options) in [
        ("Recovery(", 3), ("Theme(", 3), ("WireStyle(", 4), ("Renderer(", 2), ("WheelMode(", 2), ("DragAction(", 2), ("FlowStyle(", 5),
        ("Density(", 3), ("CardDensity(", 3), ("folder field", 5), ("standard folders", 5), ("AddPath(", 5), ("Browse(", 5),
        ("session field", 1), ("CreateSession", 1), ("SwitchSession(", 2), ("AskDeleteSession(", 2),
        ("PaletteMenu", 1), ("OpenThemesFolder", 1), ("Reset", 1), ("search field", 1),
    ] {
        assert_eq!(count(what), options, "{what} in {tried:?}");
    }

    check_plugin_folders(&mut desk, &home);
    check_sessions(&mut desk);

    desk.send(Msg::Reset);
    let (now, mut want) = (desk.prefs(), demo::default_preferences());
    want["hidden_hw_volume"] = now["hidden_hw_volume"].clone();
    assert_eq!(now, want, "Reset did not bring back the defaults");
    desk.check_applied(&now, "Reset");
    check_renderer_switch(&mut desk);
    println!("all settings work");
}

fn check_renderer_switch(desk: &mut Desk) {
    let size = Size::new(900.0, 700.0);
    desk.app.windows.insert(window::Id::unique(), Target::Main);
    desk.app.sizes.insert(desk.id, size);
    desk.send(Msg::FlowStyle(1));
    crate::renderer::choose();
    let shown = |d: &Desk| (d.app.main_window().unwrap(), d.app.window_of(Window::Preferences).unwrap());
    let pick = |i| Message::Preferences(Msg::Renderer(i));
    let toggle = || Message::Main(main_window::Msg::ToggleRenderer);
    for (message, cpu) in [(pick(0), false), (pick(1), true), (pick(1), true), (pick(0), false), (toggle(), true), (toggle(), false)] {
        let (before, was_on_cpu) = (shown(desk), crate::renderer::on_cpu());
        let _ = desk.app.update(message);
        let after = shown(desk);
        let reopened = was_on_cpu != cpu;
        assert_eq!(crate::renderer::on_cpu(), cpu);
        assert_eq!(desk.app.windows.len(), 2);
        assert_eq!([before.0 != after.0, before.1 != after.1], [reopened; 2]);
        assert_eq!(desk.app.sizes[&after.1], size);
        assert_eq!(desk.app.main.graph.flow, !cpu);
        assert_eq!(desk.prefs()["flow"], true);
    }
    let polls_with_new_node = [false, true].map(|new_node| {
        desk.app.main.graph.cue_running = new_node;
        desk.app.needs_steady_polls()
    });
    assert_eq!(polls_with_new_node[0], polls_with_new_node[1], "a new node keeps ZestBay checking for changes");
    let drawn_by = |d: &mut Desk, software| {
        let before = shown(d);
        let _ = d.app.update(Message::Main(main_window::Msg::Graph(GraphEvent::DrawnBy { software })));
        assert_eq!(before, shown(d));
        assert_eq!([crate::renderer::on_cpu(), crate::renderer::fell_back()], [software; 2]);
        assert_eq!(d.app.main.graph.flow, !software);
        assert_eq!([&d.prefs()["flow"], &d.prefs()["renderer"]], [&json!(true), &json!("gpu")]);
    };
    for software in [false, true, true, false, true] {
        drawn_by(desk, software);
    }
    assert!(desk.app.main.graph.toast.is_some());
    for next in ["cpu", "gpu"] {
        let _ = desk.app.update(toggle());
        assert_eq!(desk.prefs()["renderer"], next);
        assert!(!crate::renderer::fell_back());
        assert_eq!(desk.app.main.graph.flow, next == "gpu");
    }
    let pretend = "AdapterInfo {\n    name: \"llvmpipe\",\n    device_type: Cpu,\n}";
    crate::renderer::watch(&format!("Available adapters: [\n{pretend}]"));
    crate::renderer::watch(&format!("Selected: {pretend}"));
    let before = shown(desk);
    for software in [false, false, true] {
        let _ = desk.app.update(Message::Main(main_window::Msg::Graph(GraphEvent::DrawnBy { software })));
        assert!(crate::renderer::fell_back() && crate::renderer::on_cpu() && !desk.app.main.graph.flow);
        assert_eq!(desk.prefs()["renderer"], "gpu");
    }
    let after = shown(desk);
    assert!(before.0 != after.0 && before.1 != after.1);
    crate::renderer::watch("Available adapters: []");
    assert!(crate::renderer::card().is_none());
}

fn check_plugin_folders(desk: &mut Desk, home: &Path) {
    let folder = home.join("my plugins").display().to_string();
    for format in FORMATS {
        let saved = |d: &mut Desk| {
            let formats: Value = serde_json::from_str(&d.app.ctl().get_plugin_paths_json()).unwrap();
            let entry = formats.as_array().unwrap().iter().find(|f| f["key"] == format).cloned();
            entry.unwrap_or_else(|| panic!("no {format} in {formats}"))
        };
        let has = |v: &Value| v["extra"].as_array().unwrap().iter().any(|e| e["path"] == folder.as_str());
        desk.send(Msg::PathInput(format.into(), folder.clone()));
        desk.send(Msg::AddPath(format.into()));
        assert!(has(&saved(desk)), "{format} folder was not added");
        desk.send(Msg::RemovePath(format.into(), folder.clone()));
        assert!(!has(&saved(desk)), "{format} folder was not removed");
        for on in [false, true] {
            desk.send(Msg::StandardPaths(format.into(), on));
            assert_eq!(saved(desk)["standard"], on, "{format} standard folders");
        }
    }
}

fn check_sessions(desk: &mut Desk) {
    let exists = || crate::session::list().iter().any(|s| s == "rehearsal");
    desk.send(Msg::NewSessionInput("rehearsal".into()));
    desk.send(Msg::CreateSession);
    assert!(exists());
    desk.send(Msg::AskDeleteSession("rehearsal".into()));
    desk.send(Msg::CancelDeleteSession);
    assert!(exists());
    desk.send(Msg::AskDeleteSession("rehearsal".into()));
    desk.send(Msg::ConfirmDeleteSession);
    assert!(!exists());
}
