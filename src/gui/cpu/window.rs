use std::collections::VecDeque;
use std::num::NonZeroU32;

use iced::advanced::graphics::compositor::{self, Information, SurfaceError};
use iced::advanced::graphics::error::{Error, Reason};
use iced::advanced::graphics::{self, Settings, Shell, Viewport};
use iced::{Color, Size};

use super::picture::{Area, Picture};
use super::Renderer;
use super::exposed::Exposed;

pub const NAME: &str = "tiny-skia";
const REMEMBERED: usize = 4;

pub fn is_ours(backend: Option<&str>) -> bool {
    matches!(backend, None | Some("tiny-skia" | "tiny_skia"))
}

pub struct Compositor {
    context: softbuffer::Context<Box<dyn compositor::Display>>,
    settings: Settings,
}

pub struct Surface {
    window: softbuffer::Surface<Box<dyn compositor::Display>, Box<dyn compositor::Window>>,
    picture: Picture,
    changes: VecDeque<Vec<Area>>,
    exposed: Option<Exposed>,
}

fn stale(changes: &VecDeque<Vec<Area>>, age: usize, whole: Area) -> Vec<Area> {
    if age == 0 || age > changes.len() {
        return vec![whole];
    }
    let mut areas: Vec<Area> = Vec::new();
    for area in changes.iter().take(age).flatten() {
        if !areas.iter().any(|known| known.holds(area)) {
            areas.retain(|known| !area.holds(known));
            areas.push(*area);
        }
    }
    areas
}

fn damage(areas: &[Area]) -> Vec<softbuffer::Rect> {
    areas
        .iter()
        .filter(|area| !area.is_empty())
        .filter_map(|area| {
            Some(softbuffer::Rect {
                x: area.x as u32,
                y: area.y as u32,
                width: NonZeroU32::new(area.width as u32)?,
                height: NonZeroU32::new(area.height as u32)?,
            })
        })
        .collect()
}

impl graphics::Compositor for Compositor {
    type Renderer = Renderer;
    type Surface = Surface;

    async fn with_backend(
        settings: Settings,
        display: impl compositor::Display + Clone,
        _compatible_window: impl compositor::Window + Clone,
        _shell: Shell,
        backend: Option<&str>,
    ) -> Result<Self, Error> {
        let refused = |reason| Error::GraphicsAdapterNotFound { backend: NAME, reason };
        if !is_ours(backend) {
            let preferred_backend = backend.unwrap_or_default().to_owned();
            return Err(refused(Reason::DidNotMatch { preferred_backend }));
        }
        let context = softbuffer::Context::new(Box::new(display) as Box<dyn compositor::Display>)
            .map_err(|error| refused(Reason::RequestFailed(error.to_string())))?;
        Ok(Self { context, settings })
    }

    fn create_renderer(&self) -> Renderer {
        Renderer::new(self.settings.default_font, self.settings.default_text_size)
    }

    fn create_surface<W: compositor::Window + Clone>(&mut self, window: W, width: u32, height: u32) -> Surface {
        let exposed = Exposed::watch(&window);
        let window = softbuffer::Surface::new(&self.context, Box::new(window) as Box<dyn compositor::Window>)
            .expect("The window system offers no way to draw on the CPU");
        let mut surface = Surface { window, picture: Picture::new(Size::new(0, 0)), changes: VecDeque::new(), exposed };
        self.configure_surface(&mut surface, width, height);
        surface
    }

    fn configure_surface(&mut self, surface: &mut Surface, width: u32, height: u32) {
        let (Some(w), Some(h)) = (NonZeroU32::new(width), NonZeroU32::new(height)) else {
            return;
        };
        if let Err(error) = surface.window.resize(w, h) {
            log::error!("The window could not be resized: {error}");
        }
        surface.picture = Picture::new(Size::new(width, height));
        surface.changes.clear();
    }

    fn information(&self) -> Information {
        Information { adapter: String::from("CPU"), backend: String::from(NAME) }
    }

    fn present(
        &mut self,
        renderer: &mut Renderer,
        surface: &mut Surface,
        viewport: &Viewport,
        background_color: Color,
        on_pre_present: impl FnOnce(),
    ) -> Result<(), SurfaceError> {
        if surface.picture.size() != viewport.physical_size() {
            return Err(SurfaceError::Outdated);
        }
        let lost = surface.exposed.as_mut().is_some_and(Exposed::lost);
        let mut buffer = surface.window.buffer_mut().map_err(|_| SurfaceError::Lost)?;
        renderer.scale = viewport.scale_factor();
        let scene = renderer.recording.scene();
        let changed = surface.picture.update(&scene, &mut renderer.brush, renderer.scale, background_color);
        surface.changes.push_front(changed);
        surface.changes.truncate(REMEMBERED);
        for area in stale(&surface.changes, usize::from(buffer.age()), surface.picture.whole()) {
            surface.picture.copy_to(&mut buffer, area);
        }
        let damage = if lost { damage(&[surface.picture.whole()]) } else { damage(&surface.changes[0]) };
        on_pre_present();
        buffer.present_with_damage(&damage).map_err(|_| SurfaceError::Lost)
    }

    fn screenshot(&mut self, renderer: &mut Renderer, viewport: &Viewport, background_color: Color) -> Vec<u8> {
        iced::advanced::renderer::Headless::screenshot(
            renderer,
            viewport.physical_size(),
            viewport.scale_factor(),
            background_color,
        )
    }
}
