use std::io::Write;
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::task::{Context, Poll, Waker};
use std::time::{Duration, Instant};

use iced::advanced::renderer::{Headless, Style};
use iced::{Event, Size, mouse, window};
use iced_runtime::user_interface::{Cache, UserInterface};

use super::{App, Message, Target};
use crate::gui::graph_ui;
use crate::gui::main_window::{MenuKind, Msg};
use crate::gui::screen::Window;
use crate::gui::screens::cpu_overlay;
use crate::gui::widgets;
use crate::ui::controller::demo::{self, Look};

const OUT_ENV: &str = "ZESTBAY_SCREENSHOTS";
const SCALE: u32 = 2;
const MAIN: Size = Size::new(1440.0, 860.0);
const ADD_METER_ENTRY: usize = 9;
const CPU_EXTRA_HEIGHT: f32 = 180.0;
const CPU_SAMPLES: usize = 12;
const MIXER_WINDOW: Size = Size::new(2200.0, 860.0);

const DARK: Look = Look { dark: true, palette: "zest", wires: "bezier" };
const LIGHT: Look = Look { dark: false, ..DARK };

fn renderer() -> iced::Renderer {
    let mut future = pin!(iced::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
    match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(Some(renderer)) => renderer,
        _ => panic!("the software renderer could not start"),
    }
}

struct Studio {
    home: PathBuf,
    out: PathBuf,
    renderer: iced::Renderer,
}

struct Scene<'a> {
    studio: &'a mut Studio,
    app: App,
    id: window::Id,
    cache: Option<Cache>,
    pointer: mouse::Cursor,
}

impl Studio {
    fn scene(&mut self, look: &Look, target: Target, size: Size) -> Scene<'_> {
        let mut app = App::with_controller(demo::controller(&self.home, look));
        let _ = app.start();
        let id = window::Id::unique();
        app.windows.insert(id, target);
        app.sizes.insert(id, size);
        if let Target::Screen(which) = target {
            let _ = app.screen_open(which);
        }
        let mut scene = Scene {
            studio: self,
            app,
            id,
            cache: Some(Cache::new()),
            pointer: mouse::Cursor::Unavailable,
        };
        scene.settle();
        scene
    }

    fn main(&mut self, look: &Look) -> Scene<'_> {
        self.scene(look, Target::Main, MAIN)
    }

    fn screen(&mut self, look: &Look, which: Window) -> Scene<'_> {
        self.scene(look, Target::Screen(which), App::screen_settings(which).size)
    }
}

impl Scene<'_> {
    fn size(&self) -> Size {
        self.app.sizes[&self.id]
    }

    fn send(&mut self, message: Message) {
        let _ = self.app.update(message);
        self.app.controller.take_signals();
    }

    fn event(&mut self, event: Event) {
        let mut messages = Vec::new();
        let mut interface = UserInterface::build(
            self.app.view(self.id),
            self.size(),
            self.cache.take().unwrap_or_default(),
            &mut self.studio.renderer,
        );
        let _ = interface.update(
            &[event],
            self.pointer,
            &mut self.studio.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut messages,
        );
        self.cache = Some(interface.into_cache());
        for message in messages {
            self.send(message);
        }
    }

    fn settle(&mut self) {
        for _ in 0..4 {
            self.event(redraw());
            if self.app.windows[&self.id] == Target::Main {
                self.send(Message::Main(Msg::MeterPoll));
                self.send(Message::Main(Msg::FlowPoll));
                let _ = self.app.with_main(|main, cx| main.tick(cx));
            }
        }
        let now = std::time::Instant::now();
        for step in 0..10 {
            self.app.main.graph.step_flow(now + std::time::Duration::from_millis(step * 100));
        }
    }

    fn right_click_node(&mut self, node: u32) {
        let graph = &self.app.main.graph;
        let corner = graph.node_positions[&node];
        let at = graph.to_screen(corner.x + graph.get_node_width(node) - 14.0, corner.y + 12.0);
        self.right_click(graph.window_point(at));
    }

    fn right_click_port(&mut self, port: u32) {
        let graph = &self.app.main.graph;
        let spot = &graph.port_positions[&port];
        let at = graph.to_screen(spot.cx, spot.cy);
        self.right_click(graph.window_point(at));
    }

    fn right_click(&mut self, at: iced::Point) {
        self.pointer = mouse::Cursor::Available(at);
        self.event(Event::Mouse(mouse::Event::CursorMoved { position: at }));
        self.event(Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)));
        self.event(Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right)));
        self.pointer = mouse::Cursor::Unavailable;
        self.settle();
    }

    fn shoot(&mut self, name: &str) {
        self.settle();
        let size = self.size();
        let style = Style { text_color: self.app.colors.text_primary };
        let theme = self.app.theme(self.id);
        let background = theme.palette().background;
        let mut interface = UserInterface::build(
            self.app.view(self.id),
            size,
            self.cache.take().unwrap_or_default(),
            &mut self.studio.renderer,
        );
        let _ = interface.update(
            &[redraw()],
            self.pointer,
            &mut self.studio.renderer,
            &mut iced::advanced::clipboard::Null,
            &mut Vec::new(),
        );
        interface.draw(&mut self.studio.renderer, &theme, &style, self.pointer);
        self.cache = Some(interface.into_cache());
        let pixels = Size::new(size.width as u32 * SCALE, size.height as u32 * SCALE);
        let rgba = self.studio.renderer.screenshot(pixels, SCALE as f32, background);
        save(&self.studio.out.join(format!("{name}.pam")), pixels, &rgba);
    }
}

fn redraw() -> Event {
    Event::Window(window::Event::RedrawRequested(Instant::now()))
}

fn save(path: &Path, size: Size<u32>, rgba: &[u8]) {
    let mut file = std::fs::File::create(path).expect("the picture can be created");
    write!(
        file,
        "P7\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        size.width, size.height
    )
    .and_then(|()| file.write_all(rgba))
    .expect("the picture can be written");
}

#[test]
#[ignore = "run design/screenshots/render.sh instead"]
fn render_screenshots() {
    let (Some(out), Some(home)) = (std::env::var_os(OUT_ENV), std::env::var_os("HOME")) else {
        panic!("{OUT_ENV} is not set: run design/screenshots/render.sh");
    };
    widgets::text_width("ZestBay", widgets::SANS, 12.0);
    let mut studio = Studio { home: home.into(), out: out.into(), renderer: renderer() };

    studio.main(&DARK).shoot("main-dark");
    studio.main(&LIGHT).shoot("main-light");

    let mut presets = studio.main(&DARK);
    let _ = presets.app.with_main(|main, cx| {
        cx.ctl().set_plugin_parameter(demo::MIXER, 1, 1.1);
        main.graph.refresh_data(cx);
        main.graph.open_preset_menu(demo::MIXER, cx);
    });
    presets.shoot("presets");

    let mut profiles = studio.main(&DARK);
    let _ = profiles.app.with_main(|main, cx| {
        let node = main.graph.find_node_data(demo::HEADPHONES).cloned();
        main.graph.open_node_profile_menu(&node.expect("the headphones are on the canvas"), cx);
    });
    profiles.shoot("profile-menu");

    let mut sessions = studio.main(&DARK);
    sessions.send(Message::Main(Msg::OpenMenu(MenuKind::Session)));
    sessions.shoot("sessions");

    let mut port = studio.main(&DARK);
    port.right_click_port(demo::MIXER_FIRST_INPUT);
    port.shoot("port-menu");

    let mut meters = studio.main(&DARK);
    meters.right_click(iced::Point::new(690.0, 118.0));
    meters.send(Message::Main(Msg::Ui(graph_ui::Msg::MenuPath(vec![ADD_METER_ENTRY]))));
    meters.shoot("meter-menu");

    let mut node = studio.main(&DARK);
    node.right_click_node(demo::DAW_SINK);
    node.shoot("node-meters");

    let mut mixer = studio.scene(&DARK, Target::Main, MIXER_WINDOW);
    mixer.app.main.graph.mixer_open = true;
    mixer.shoot("mixer");

    studio.screen(&DARK, Window::Rules).shoot("rules");
    studio.screen(&DARK, Window::PluginBrowser).shoot("add-plugin");
    let mut parameters = studio.screen(&DARK, Window::PluginParams);
    let _ = parameters.app.with_cx(|screens, cx| screens.plugin_params.open_for_node(demo::MIXER, cx));
    parameters.shoot("parameters");

    let mut size = App::screen_settings(Window::CpuOverlay).size;
    size.height += CPU_EXTRA_HEIGHT;
    let mut cpu = studio.scene(&DARK, Target::Screen(Window::CpuOverlay), size);
    cpu.send(Message::CpuOverlay(cpu_overlay::Msg::ToggleMeters));
    for _ in 0..CPU_SAMPLES {
        std::thread::sleep(Duration::from_millis(250));
        cpu.send(Message::CpuOverlay(cpu_overlay::Msg::Refresh));
    }
    cpu.send(Message::CpuOverlay(cpu_overlay::Msg::Frame));
    cpu.shoot("cpu-usage");

    studio.screen(&LIGHT, Window::Preferences).shoot("preferences");

    for palette in ["catppuccin", "gruvbox", "nord"] {
        let look = Look { palette, wires: "circuit", ..DARK };
        studio.main(&look).shoot(&format!("theme-{palette}"));
    }
    studio.main(&Look { palette: "solarized", wires: "circuit", ..LIGHT }).shoot("theme-solarized");
    studio.main(&Look { wires: "circuit", ..DARK }).shoot("wires-circuit");
}
