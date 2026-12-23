mod changes;
mod blend;
mod brush;
mod canvas;
mod exposed;
mod icons;
mod item;
mod letters;
mod lines;
mod picture;
#[cfg(test)]
mod tests;
mod window;

use std::collections::HashMap;
use std::sync::Arc;

use iced::advanced::graphics::cache::{Cached, Group};
use iced::advanced::graphics::text::{Editor, Paragraph, Raw};
use iced::advanced::graphics::{Image, Mesh, compositor, geometry, mesh, text as drawn_text};
use iced::advanced::renderer::{Headless, Quad};
use iced::advanced::{image, svg, text};
use iced::{Background, Color, Font, Pixels, Point, Rectangle, Size, Transformation};

use iced_tiny_skia::Primitive;
use brush::Brush;
use item::{Dots, Item, Shape, Outline};
use picture::Picture;

type Engine = iced_tiny_skia::Renderer;

#[derive(Debug, Clone, Copy, PartialEq)]
struct Slide {
    area: Rectangle,
    at: Point,
    zoom: f32,
}

#[derive(Debug, Default)]
struct Layer {
    clip: Rectangle,
    stages: [Vec<Item>; 4],
}

#[derive(Debug)]
struct Recording {
    layers: Vec<Layer>,
    open: Vec<usize>,
    moves: Vec<Transformation>,
    slide: Option<Slide>,
    done: Option<Scene>,
}

#[derive(Debug, Clone)]
struct Scene {
    items: Arc<[Item]>,
    slide: Option<Slide>,
}

impl Recording {
    fn new(bounds: Rectangle) -> Self {
        let layers = vec![Layer { clip: bounds, ..Layer::default() }];
        Self { layers, open: vec![0], moves: vec![Transformation::IDENTITY], slide: None, done: None }
    }

    fn placed(&self) -> Transformation {
        self.moves.last().copied().unwrap_or(Transformation::IDENTITY)
    }

    fn add(&mut self, shape: Shape) {
        let Some(layer) = self.open.last().and_then(|&open| self.layers.get_mut(open)) else {
            return;
        };
        let stage = shape.stage();
        if let Some(item) = Item::new(shape, layer.clip) {
            layer.stages[stage].push(item);
        }
    }

    fn scene(&mut self) -> Scene {
        let recorded = || Scene {
            items: self.layers.drain(..).flat_map(|layer| layer.stages.into_iter().flatten()).collect(),
            slide: self.slide,
        };
        self.done.get_or_insert_with(recorded).clone()
    }
}

#[derive(Debug)]
struct Measured {
    whole: Option<Rectangle>,
    outlines: Arc<[Outline]>,
    used: bool,
    _parts: Arc<[Primitive]>,
}

#[derive(Debug)]
pub struct Renderer {
    font: Font,
    text_size: Pixels,
    recording: Recording,
    brush: Brush,
    measured: HashMap<usize, Measured>,
    scale: f32,
}

impl Renderer {
    pub fn new(font: Font, text_size: Pixels) -> Self {
        Self {
            font,
            text_size,
            recording: Recording::new(Rectangle::INFINITE),
            brush: Brush::new(font, text_size),
            measured: HashMap::new(),
            scale: 1.0,
        }
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn slides(&mut self, area: Rectangle, at: Point, zoom: f32) {
        self.recording.slide = Some(Slide { area, at, zoom });
    }

    pub fn draw_dots(&mut self, area: Rectangle, start: Point, step: f32, size: f32, color: Color) {
        self.recording.add(Shape::Dots(Dots { area, start, step, size, color }));
    }

    fn measure(&mut self, parts: &Arc<[Primitive]>) -> Option<(Rectangle, Arc<[Outline]>)> {
        let known = self.measured.entry(parts.as_ptr().addr()).or_insert_with(|| {
            let outlines: Arc<[Outline]> = parts.iter().map(Outline::new).collect();
            let whole = outlines.iter().map(|o| o.reach).reduce(|a, b| a.union(&b));
            Measured { whole, outlines, _parts: parts.clone(), used: true }
        });
        known.used = true;
        Some((known.whole?, known.outlines.clone()))
    }
}

impl iced::advanced::Renderer for Renderer {
    fn start_layer(&mut self, bounds: Rectangle) {
        let clip = bounds * self.recording.placed();
        self.recording.open.push(self.recording.layers.len());
        self.recording.layers.push(Layer { clip, ..Layer::default() });
    }

    fn end_layer(&mut self) {
        self.recording.open.pop();
    }

    fn start_transformation(&mut self, transformation: Transformation) {
        let placed = self.recording.placed() * transformation;
        self.recording.moves.push(placed);
    }

    fn end_transformation(&mut self) {
        self.recording.moves.pop();
    }

    fn fill_quad(&mut self, quad: Quad, background: impl Into<Background>) {
        let bounds = quad.bounds * self.recording.placed();
        self.recording.add(Shape::Quad { quad: Quad { bounds, ..quad }, background: background.into() });
    }

    fn reset(&mut self, new_bounds: Rectangle) {
        self.recording = Recording::new(new_bounds);
        self.measured.retain(|_, known| std::mem::take(&mut known.used));
    }

    fn allocate_image(
        &mut self,
        handle: &image::Handle,
        callback: impl FnOnce(Result<image::Allocation, image::Error>) + Send + 'static,
    ) {
        self.brush.engine.allocate_image(handle, callback);
    }
}

impl text::Renderer for Renderer {
    type Font = Font;
    type Paragraph = Paragraph;
    type Editor = Editor;

    const ICON_FONT: Font = <Engine as text::Renderer>::ICON_FONT;
    const CHECKMARK_ICON: char = <Engine as text::Renderer>::CHECKMARK_ICON;
    const ARROW_DOWN_ICON: char = <Engine as text::Renderer>::ARROW_DOWN_ICON;
    const SCROLL_UP_ICON: char = <Engine as text::Renderer>::SCROLL_UP_ICON;
    const SCROLL_DOWN_ICON: char = <Engine as text::Renderer>::SCROLL_DOWN_ICON;
    const SCROLL_LEFT_ICON: char = <Engine as text::Renderer>::SCROLL_LEFT_ICON;
    const SCROLL_RIGHT_ICON: char = <Engine as text::Renderer>::SCROLL_RIGHT_ICON;
    const ICED_LOGO: char = <Engine as text::Renderer>::ICED_LOGO;

    fn default_font(&self) -> Font {
        self.font
    }

    fn default_size(&self) -> Pixels {
        self.text_size
    }

    fn fill_paragraph(&mut self, text: &Paragraph, position: Point, color: Color, clip: Rectangle) {
        let at = self.recording.placed();
        self.recording.add(Shape::Label { paragraph: text.clone(), position, color, clip, at });
    }

    fn fill_editor(&mut self, editor: &Editor, position: Point, color: Color, clip: Rectangle) {
        let at = self.recording.placed();
        self.recording.add(Shape::Editor { editor: editor.downgrade(), position, color, clip, at });
    }

    fn fill_text(&mut self, text: text::Text, position: Point, color: Color, clip: Rectangle) {
        let at = self.recording.placed();
        self.recording.add(Shape::Text { text, position, color, clip, at });
    }
}

impl drawn_text::Renderer for Renderer {
    fn fill_raw(&mut self, raw: Raw) {
        let at = self.recording.placed();
        self.recording.add(Shape::Raw { raw, at });
    }
}

impl geometry::Renderer for Renderer {
    type Geometry = iced_tiny_skia::Geometry;
    type Frame = iced_tiny_skia::geometry::Frame;

    fn new_frame(&self, bounds: Rectangle) -> Self::Frame {
        iced_tiny_skia::geometry::Frame::new(bounds)
    }

    fn draw_geometry(&mut self, geometry: Self::Geometry) {
        let at = self.recording.placed();
        let drawing = geometry.cache(Group::unique(), None);
        for image in drawing.images.iter() {
            self.recording.add(Shape::Picture { image: image.clone(), at });
        }
        self.recording.add(Shape::Writing { texts: drawing.text, clip: drawing.clip_bounds, at });
        if let Some((whole, outlines)) = self.measure(&drawing.primitives) {
            self.recording.add(Shape::Drawing { parts: drawing.primitives, outlines, whole, clip: drawing.clip_bounds, at });
        }
    }
}

impl mesh::Renderer for Renderer {
    fn draw_mesh(&mut self, _mesh: Mesh) {}

    fn draw_mesh_cache(&mut self, _cache: mesh::Cache) {}
}

impl image::Renderer for Renderer {
    type Handle = image::Handle;

    fn load_image(&self, handle: &image::Handle) -> Result<image::Allocation, image::Error> {
        image::Renderer::load_image(&self.brush.engine, handle)
    }

    fn measure_image(&self, handle: &image::Handle) -> Option<Size<u32>> {
        image::Renderer::measure_image(&self.brush.engine, handle)
    }

    fn draw_image(&mut self, image: image::Image, bounds: Rectangle, clip_bounds: Rectangle) {
        let at = self.recording.placed();
        self.recording.add(Shape::Picture { image: Image::Raster { image, bounds, clip_bounds }, at });
    }
}

impl svg::Renderer for Renderer {
    fn measure_svg(&self, handle: &svg::Handle) -> Size<u32> {
        svg::Renderer::measure_svg(&self.brush.engine, handle)
    }

    fn draw_svg(&mut self, svg: svg::Svg, bounds: Rectangle, clip_bounds: Rectangle) {
        let at = self.recording.placed();
        self.recording.add(Shape::Picture { image: Image::Vector { svg, bounds, clip_bounds }, at });
    }
}

impl compositor::Default for Renderer {
    type Compositor = window::Compositor;
}

impl Headless for Renderer {
    async fn new(font: Font, text_size: Pixels, backend: Option<&str>) -> Option<Self> {
        window::is_ours(backend).then(|| Self::new(font, text_size))
    }

    fn name(&self) -> String {
        window::NAME.to_owned()
    }

    fn screenshot(&mut self, size: Size<u32>, scale_factor: f32, background: Color) -> Vec<u8> {
        self.scale = scale_factor;
        let mut picture = Picture::new(size);
        picture.update(&self.recording.scene(), &mut self.brush, scale_factor, background);
        picture.rgba()
    }
}
