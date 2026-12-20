use std::collections::HashMap;

use iced::advanced::Renderer as _;
use iced::advanced::graphics::{Image, Viewport};
use iced::advanced::image::{self, Renderer as _};
use iced::advanced::svg::{Renderer as _, Svg};
use iced::{Color, Rectangle, Size};
use tiny_skia::{Mask, PixmapMut};

use super::Engine;
use super::canvas::Sheet;

const MOST: usize = 512;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Source {
    Svg(u64, Option<[u8; 4]>),
    Image(image::Id),
}

#[derive(Debug, Default)]
pub struct Icons {
    ready: HashMap<(Source, Size<u32>), Option<Sheet>>,
}

fn render(engine: &mut Engine, image: &Image, size: Size<u32>) -> Option<Sheet> {
    let bounds = Rectangle::with_size(Size::new(size.width as f32, size.height as f32));
    let mut pixels = vec![0u32; size.width as usize * size.height as usize];
    engine.reset(bounds);
    match image {
        Image::Vector { svg, .. } => engine.draw_svg(Svg { opacity: 1.0, ..svg.clone() }, bounds, bounds),
        Image::Raster { image, .. } => engine.draw_image(image::Image { opacity: 1.0, ..image.clone() }, bounds, bounds),
    }
    engine.draw(
        &mut PixmapMut::from_bytes(bytemuck::cast_slice_mut(&mut pixels), size.width, size.height)?,
        &mut Mask::new(size.width, size.height)?,
        &Viewport::with_physical_size(size, 1.0),
        &[bounds],
        Color::TRANSPARENT,
    );
    Some(Sheet::Pixels { width: size.width as usize, pixels })
}

impl Icons {
    pub fn get(&mut self, engine: &mut Engine, image: &Image, size: Size<u32>) -> Option<&Sheet> {
        let source = match image {
            Image::Vector { svg, .. } => Source::Svg(svg.handle.id(), svg.color.map(Color::into_rgba8)),
            Image::Raster { image, .. } => Source::Image(image.handle.id()),
        };
        if self.ready.len() >= MOST && !self.ready.contains_key(&(source, size)) {
            self.ready.clear();
        }
        self.ready.entry((source, size)).or_insert_with(|| render(engine, image, size)).as_ref()
    }
}
