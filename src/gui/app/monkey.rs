use std::collections::{HashSet, VecDeque};
use std::path::Path;
use std::pin::pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use iced::advanced::renderer::{Headless, Style};
use iced::keyboard::{Key, Modifiers, key::Named};
use iced::{Event, Point, Size, keyboard, mouse, window};
use iced_runtime::user_interface::{Cache, UserInterface};

use super::{App, Message, Target};
use crate::gui::graph::viewport::{MAX_ZOOM, MIN_ZOOM};
use crate::gui::screen::Window;
use crate::gui::theme::{Colors, PALETTE_IDS};
use crate::gui::widgets;
use crate::ui::controller::demo::{self, Look};

const HOME_ENV: &str = "ZESTBAY_MONKEY_HOME";
const SCREENS: [Window; 9] = [
    Window::PluginBrowser,
    Window::PluginParams,
    Window::Preferences,
    Window::Rules,
    Window::PluginManager,
    Window::Extensions,
    Window::MidiMappings,
    Window::CpuOverlay,
    Window::About,
];
const KEPT_EVENTS: usize = 40;
const REPORT_EVERY: Duration = Duration::from_secs(30);

struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % u64::from(sides.max(1))) as u32
    }
}

type Trail = Arc<Mutex<VecDeque<String>>>;

struct Monkey {
    app: App,
    renderer: crate::gui::Renderer,
    caches: Vec<(window::Id, Cache)>,
    pointer: Point,
    dice: Dice,
    trail: Trail,
    slowest_draw: Duration,
    slowest_event: Duration,
    drawn: u64,
    sent: u64,
}

fn renderer() -> crate::gui::Renderer {
    let mut future = pin!(crate::gui::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Some(renderer)) => renderer,
        _ => panic!("the software renderer could not start"),
    }
}

fn memory_mb() -> u64 {
    let text = std::fs::read_to_string("/proc/self/statm").unwrap_or_default();
    text.split(' ').nth(1).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0) * 4096 / 1_048_576
}

fn pressed(key: Key, modifiers: Modifiers) -> Event {
    let text = match &key {
        Key::Character(c) => Some(c.clone()),
        _ => None,
    };
    Event::Keyboard(keyboard::Event::KeyPressed {
        key: key.clone(),
        modified_key: key,
        physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
        location: keyboard::Location::Standard,
        modifiers,
        text,
        repeat: false,
    })
}

fn quits(message: &Message) -> bool {
    let text = match message {
        Message::Main(m) => format!("{m:?}"),
        Message::Key(_, key, modifiers) if modifiers.command() && *key == Key::Character("q".into()) => return true,
        _ => return false,
    };
    text == "Quit" || text.contains("MenuPick(Quit)")
}

impl Monkey {
    fn new(home: &Path, seed: u64, trail: Trail) -> Self {
        let app = App::with_controller(demo::controller(home, &Look { dark: true, palette: "zest", wires: "bezier" }));
        let mut monkey = Self {
            app,
            renderer: renderer(),
            caches: Vec::new(),
            pointer: Point::ORIGIN,
            dice: Dice(seed | 1),
            trail,
            slowest_draw: Duration::ZERO,
            slowest_event: Duration::ZERO,
            drawn: 0,
            sent: 0,
        };
        monkey.app.engine().reply(Box::new(App::begin));
        monkey.app.settle();
        assert!(monkey.app.main_window().is_some());
        monkey
    }

    fn note(&self, what: String) {
        let mut trail = self.trail.lock().unwrap();
        if trail.len() >= KEPT_EVENTS {
            trail.pop_front();
        }
        trail.push_back(what);
    }

    fn may_pick_quit(&self, message: &Message) -> bool {
        matches!(message, Message::Key(_, Key::Named(Named::Enter | Named::Space), _)) && self.app.main.app_menu_open()
    }

    fn send(&mut self, message: Message) {
        if quits(&message) || self.may_pick_quit(&message) {
            return;
        }
        self.note(format!("{message:?}").chars().take(300).collect());
        let _ = self.app.update(message);
        self.maybe_settle();
    }

    fn maybe_settle(&mut self) {
        if self.dice.roll(3) > 0 {
            self.app.settle();
        }
    }

    fn cache(&mut self, id: window::Id) -> Cache {
        match self.caches.iter().position(|(i, _)| *i == id) {
            Some(at) => self.caches.swap_remove(at).1,
            None => Cache::new(),
        }
    }

    fn size(&self, id: window::Id) -> Size {
        self.app.sizes.get(&id).copied().unwrap_or(Size::new(800.0, 600.0))
    }

    fn events(&mut self, id: window::Id, events: &[Event]) {
        let started = Instant::now();
        let cache = self.cache(id);
        let size = self.size(id);
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(self.app.view(id), size, cache, &mut self.renderer);
        let _ = ui.update(
            events,
            mouse::Cursor::Available(self.pointer),
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        let cache = ui.into_cache();
        self.caches.push((id, cache));
        for event in events {
            if let Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = event {
                messages.push(Message::Key(id, key.clone(), *modifiers));
            }
        }
        for message in messages {
            self.send(message);
        }
        self.sent += events.len() as u64;
        self.slowest_event = self.slowest_event.max(started.elapsed());
    }

    fn draw(&mut self, id: window::Id) {
        let started = Instant::now();
        let cache = self.cache(id);
        let size = self.size(id);
        let theme = self.app.theme(id);
        let style = Style { text_color: self.app.colors.text_primary };
        let cursor = mouse::Cursor::Available(self.pointer);
        let mut messages = Vec::new();
        let mut ui = UserInterface::build(self.app.view(id), size, cache, &mut self.renderer);
        let _ = ui.update(
            &[Event::Window(window::Event::RedrawRequested(started))],
            cursor,
            &mut self.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        ui.draw(&mut self.renderer, &theme, &style, cursor);
        let cache = ui.into_cache();
        self.caches.push((id, cache));
        let pixels = Size::new((size.width as u32).max(1), (size.height as u32).max(1));
        let rgba = self.renderer.screenshot(pixels, 1.0, theme.palette().background);
        assert_eq!(rgba.len(), (pixels.width * pixels.height * 4) as usize);
        self.slowest_draw = self.slowest_draw.max(started.elapsed());
        self.drawn += 1;
        for message in messages {
            self.send(message);
        }
    }

    fn some_window(&mut self) -> window::Id {
        let main = self.app.main_window();
        if let Some(id) = main
            && self.dice.roll(3) > 0
        {
            return id;
        }
        let ids: Vec<window::Id> = self.app.windows.keys().copied().collect();
        if ids.is_empty() {
            let _ = self.app.open_main_window();
            return self.app.main_window().expect("the main window opens");
        }
        ids[self.dice.roll(ids.len() as u32) as usize]
    }

    fn aim(&mut self, id: window::Id) {
        let size = self.size(id);
        let nodes: Vec<u32> = self.app.main.graph.node_positions.keys().copied().collect();
        if self.app.main_window() == Some(id) && !nodes.is_empty() && self.dice.roll(2) == 0 {
            let g = &self.app.main.graph;
            let node = nodes[self.dice.roll(nodes.len() as u32) as usize];
            let p = g.node_positions[&node];
            let dx = self.dice.roll(g.get_node_width(node) as u32 + 8) as f32 - 4.0;
            let dy = self.dice.roll(240) as f32;
            self.pointer = g.window_point(g.to_screen(p.x + dx, p.y + dy));
        } else {
            self.pointer = Point::new(self.dice.roll(size.width as u32 + 20) as f32, self.dice.roll(size.height as u32 + 20) as f32);
        }
    }

    fn moved(&self) -> Event {
        Event::Mouse(mouse::Event::CursorMoved { position: self.pointer })
    }

    fn button(&mut self) -> mouse::Button {
        match self.dice.roll(8) {
            0 | 1 => mouse::Button::Right,
            2 => mouse::Button::Middle,
            _ => mouse::Button::Left,
        }
    }

    fn click(&mut self, id: window::Id) {
        self.aim(id);
        let button = self.button();
        let down = Event::Mouse(mouse::Event::ButtonPressed(button));
        let up = Event::Mouse(mouse::Event::ButtonReleased(button));
        self.events(id, &[self.moved()]);
        self.events(id, &[down]);
        if self.app.windows.contains_key(&id) && self.dice.roll(3) == 0 {
            for _ in 0..self.dice.roll(6) {
                self.aim(id);
                self.events(id, &[self.moved()]);
                if self.dice.roll(6) == 0 {
                    self.churn();
                }
            }
        }
        if self.app.windows.contains_key(&id) && self.dice.roll(20) > 0 {
            self.events(id, &[up]);
        }
    }

    fn key(&mut self, id: window::Id) {
        let named = [
            Named::Escape, Named::Enter, Named::Tab, Named::Delete, Named::Backspace, Named::Home, Named::End, Named::Space,
            Named::ArrowLeft, Named::ArrowRight, Named::ArrowUp, Named::ArrowDown, Named::PageUp, Named::PageDown, Named::Shift,
        ];
        let letters = ["a", "z", "y", "l", "f", "w", "0", "+", "-", "?", "/", "e", "1", ".", "\u{65e5}", "\u{1f3b5}"];
        let key = if self.dice.roll(2) == 0 {
            Key::Named(named[self.dice.roll(named.len() as u32) as usize])
        } else {
            Key::Character(letters[self.dice.roll(letters.len() as u32) as usize].into())
        };
        let modifiers = match self.dice.roll(6) {
            0 => Modifiers::CTRL,
            1 => Modifiers::SHIFT,
            2 => Modifiers::CTRL | Modifiers::SHIFT,
            _ => Modifiers::empty(),
        };
        self.events(
            id,
            &[
                Event::Keyboard(keyboard::Event::ModifiersChanged(modifiers)),
                pressed(key.clone(), modifiers),
                Event::Keyboard(keyboard::Event::KeyReleased {
                    key: key.clone(),
                    modified_key: key,
                    physical_key: keyboard::key::Physical::Unidentified(keyboard::key::NativeCode::Unidentified),
                    location: keyboard::Location::Standard,
                    modifiers,
                }),
                Event::Keyboard(keyboard::Event::ModifiersChanged(Modifiers::empty())),
            ],
        );
    }

    fn resize(&mut self, id: window::Id) {
        let size = match self.dice.roll(12) {
            0 => Size::new(1.0 + self.dice.roll(60) as f32, 1.0 + self.dice.roll(60) as f32),
            _ => Size::new(200.0 + self.dice.roll(2000) as f32, 150.0 + self.dice.roll(1200) as f32),
        };
        self.send(Message::WindowEvent(id, window::Event::Resized(size)));
        self.events(id, &[Event::Window(window::Event::Resized(size))]);
    }

    fn churn(&mut self) {
        let dice = &mut self.dice;
        demo::churn(self.app.controller(), &mut |sides| dice.roll(sides));
        self.app.ctl().graph_changed();
        self.note("churn".into());
        self.maybe_settle();
    }

    fn step(&mut self) {
        let id = self.some_window();
        match self.dice.roll(100) {
            0..40 => self.click(id),
            40..52 => self.key(id),
            52..62 => {
                self.aim(id);
                let y = self.dice.roll(9) as f32 - 4.0;
                let delta = if self.dice.roll(2) == 0 {
                    mouse::ScrollDelta::Lines { x: 0.0, y }
                } else {
                    mouse::ScrollDelta::Pixels { x: self.dice.roll(400) as f32 - 200.0, y: y * 40.0 }
                };
                self.events(id, &[self.moved(), Event::Mouse(mouse::Event::WheelScrolled { delta })]);
            }
            62..82 => self.churn(),
            82..88 => self.resize(id),
            88..91 => {
                let which = SCREENS[self.dice.roll(SCREENS.len() as u32) as usize];
                let _ = self.app.open_screen(which);
                self.note(format!("open {which:?}"));
            }
            91..94 => {
                if let Some(Target::Screen(_)) = self.app.windows.get(&id) {
                    self.send(Message::WindowEvent(id, window::Event::CloseRequested));
                }
            }
            94 => self.events(id, &[Event::Window(window::Event::Unfocused), Event::Mouse(mouse::Event::CursorLeft)]),
            95 => {
                let palette = PALETTE_IDS[self.dice.roll(PALETTE_IDS.len() as u32) as usize];
                let colors = Colors::resolve(palette, self.dice.roll(2) == 0);
                self.app.colors = colors;
                self.app.main.set_colors(colors);
                self.note(format!("palette {palette}"));
                let wires = ["bezier", "straight", "stepped", "circuit"][self.dice.roll(4) as usize];
                self.app.main.graph.set_wire_style(wires);
                self.note(format!("wires {wires}"));
            }
            _ => {
                let now = Instant::now();
                self.app.engine().check();
                self.app.settle();
                let g = &self.app.main.graph;
                let dragging = g.group_dragging || g.drag_node_id.is_some();
                assert!(dragging || g.held.is_empty(), "{} cards are still held after every answer", g.held.len());
                self.send(Message::Main(crate::gui::main_window::Msg::Beat(now)));
            }
        }
        if self.dice.roll(15) == 0 {
            let id = self.some_window();
            self.draw(id);
        }
        let open: HashSet<window::Id> = self.app.windows.keys().copied().collect();
        self.caches.retain(|(id, _)| open.contains(id));
        self.check();
    }

    fn check(&self) {
        let g = &self.app.main.graph;
        assert!((MIN_ZOOM..=MAX_ZOOM).contains(&g.zoom), "zoom {}", g.zoom);
        assert!(g.pan_x.is_finite() && g.pan_y.is_finite(), "pan {} {}", g.pan_x, g.pan_y);
        for (id, p) in &g.node_positions {
            assert!(p.x.is_finite() && p.y.is_finite(), "node {id} is at {p:?}");
        }
        for n in &g.nodes {
            assert!(g.node_positions.contains_key(&n.id), "{} has no place", n.name);
        }
        assert!(self.app.windows.len() <= SCREENS.len() + 1, "{} windows", self.app.windows.len());
        let dragging = g.group_dragging || g.drag_node_id.is_some();
        let unanswered = g.held.values().all(|h| h.drops > 0);
        assert!(dragging || unanswered, "a card is held but not dragged");
    }
}

fn setting(name: &str, default: u64) -> u64 {
    std::env::var(name).ok().and_then(|v| v.parse().ok()).unwrap_or(default)
}

#[test]
#[ignore = "long random run: use `just monkey`"]
fn monkey() {
    let Some(home) = std::env::var_os(HOME_ENV).map(std::path::PathBuf::from) else {
        panic!("{HOME_ENV} is not set: use `just monkey`");
    };
    let seconds = setting("ZESTBAY_MONKEY_SECONDS", 60);
    let seed = setting("ZESTBAY_MONKEY_SEED", 1);
    let trail = Trail::default();
    let shown = trail.clone();
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        hook(info);
        if let Ok(trail) = shown.try_lock() {
            eprintln!("monkey: seed {seed}, what led to it:");
            for line in trail.iter() {
                eprintln!("    {line}");
            }
        }
    }));
    let mut monkey = Monkey::new(&home, seed, trail);
    let started = Instant::now();
    let mut reported = started;
    let mut steps = 0u64;
    while started.elapsed() < Duration::from_secs(seconds) {
        monkey.step();
        steps += 1;
        if reported.elapsed() >= REPORT_EVERY {
            reported = Instant::now();
            let g = &monkey.app.main.graph;
            eprintln!(
                "monkey: seed {seed} {}s {steps} steps, {} events, {} draws, {} nodes, {} links, {} MB, slowest event {:?}, slowest draw {:?}",
                started.elapsed().as_secs(),
                monkey.sent,
                monkey.drawn,
                g.nodes.len(),
                g.links.len(),
                memory_mb(),
                monkey.slowest_event,
                monkey.slowest_draw
            );
            monkey.slowest_event = Duration::ZERO;
            monkey.slowest_draw = Duration::ZERO;
        }
    }
    eprintln!("monkey: seed {seed} done, {steps} steps, {} MB", memory_mb());
}
