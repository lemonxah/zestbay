use iced::advanced::Renderer as _;
use iced::advanced::graphics::geometry::{Renderer as _, frame::Backend as _};
use iced::advanced::graphics::text::Paragraph;
use iced::advanced::renderer::Quad;
use iced::advanced::text::{Alignment, LineHeight, Paragraph as _, Renderer as _, Shaping, Text, Wrapping};
use iced::advanced::svg::{Renderer as _, Svg};
use iced::alignment::Vertical;
use iced::widget::canvas::{LineJoin, Path, Stroke};
use iced::{Border, Color, Pixels, Point, Rectangle, Size, Vector};
use iced_tiny_skia::Geometry;

use super::picture::Picture;
use super::{Cached as _, Group, Renderer};
use crate::gui::{glyphs, widgets};

const VIEW: Size<u32> = Size::new(700, 520);
const GRAPH: Rectangle = Rectangle { x: 0.0, y: 48.0, width: 620.0, height: 440.0 };
const BACK: Color = Color::from_rgb(0.07, 0.08, 0.1);

struct Rng(u64);

impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % n
    }

    fn spread(&mut self, by: f32) -> f32 {
        (self.below(2001) as f32 / 1000.0 - 1.0) * by
    }
}

struct Card {
    at: Point,
    shapes: <Geometry as super::Cached>::Cache,
    label: Paragraph,
}

struct World {
    cards: Vec<Card>,
    pan: Vector,
    status: String,
    menu: Option<usize>,
    meter: f32,
}

const STEP: f32 = 23.5;

fn label(content: &str) -> Paragraph {
    Paragraph::with_text(Text {
        content,
        bounds: Size::new(1000.0, 100.0),
        size: Pixels(13.0),
        line_height: LineHeight::default(),
        font: widgets::SANS,
        align_x: Alignment::Left,
        align_y: Vertical::Center,
        shaping: Shaping::Advanced,
        wrapping: Wrapping::None,
    })
}

fn drawing(size: Size, paint: impl FnOnce(&mut iced_tiny_skia::geometry::Frame)) -> <Geometry as super::Cached>::Cache {
    let mut frame = iced_tiny_skia::geometry::Frame::new(Rectangle::with_size(size));
    paint(&mut frame);
    frame.into_geometry().cache(Group::unique(), None)
}

fn card(at: Point, n: u64) -> Card {
    let tone = Color::from_rgb(0.2 + (n % 7) as f32 / 10.0, 0.3, 0.5);
    let shapes = drawing(Size::new(140.0, 90.0), |f| {
        let body = Path::rounded_rectangle(Point::new(4.0, 4.0), Size::new(130.0, 80.0), 9.0.into());
        f.fill(&body, tone);
        f.stroke(&body, Stroke::default().with_color(Color::WHITE).with_width(1.0));
    });
    Card { at, shapes, label: label(&format!("card {n}")) }
}

impl World {
    fn new(rng: &mut Rng) -> Self {
        widgets::load_fonts();
        let cards = (0..9).map(|n| card(Point::new(rng.spread(500.0), rng.spread(400.0)), n)).collect();
        Self { cards, pan: Vector::new(40.0, 30.0), status: "ready".into(), menu: None, meter: 10.0 }
    }

    fn step(&mut self, rng: &mut Rng, scale: f32) {
        let whole = |v: f32| (v * scale).round() / scale;
        match rng.below(9) {
            0..=3 => self.pan = Vector::new(whole(self.pan.x + rng.spread(40.0)), whole(self.pan.y + rng.spread(40.0))),
            4 => {
                let i = rng.below(self.cards.len() as u64) as usize;
                let mut moved = self.cards.remove(i);
                moved.at += Vector::new(rng.spread(30.0), rng.spread(30.0));
                self.cards.push(moved);
            }
            5 => self.status = format!("{} nodes", rng.below(4)),
            6 => self.menu = (rng.below(3) > 0).then(|| rng.below(5) as usize),
            7 => self.meter = rng.below(80) as f32,
            _ => {
                let n = rng.below(50);
                self.cards.pop();
                self.cards.insert(0, card(Point::new(rng.spread(400.0), rng.spread(300.0)), n));
            }
        }
        if rng.below(12) == 0 {
            self.pan += Vector::new(rng.spread(3.0), 0.37);
        }
    }

    fn draw(&self, r: &mut Renderer) {
        r.reset(Rectangle::with_size(Size::new(VIEW.width as f32, VIEW.height as f32)));
        let box_at = |r: &mut Renderer, bounds: Rectangle, radius: f32, color: Color| {
            let border = Border { radius: radius.into(), width: 1.0, color: Color::from_rgb(0.5, 0.6, 0.6) };
            r.fill_quad(Quad { bounds, border, ..Quad::default() }, color);
        };
        r.fill_quad(Quad { bounds: Rectangle::with_size(Size::new(700.0, 520.0)), ..Quad::default() }, BACK);
        box_at(r, Rectangle { x: 0.0, y: 0.0, width: 700.0, height: 520.0 }, 6.0, Color::TRANSPARENT);
        r.slides(GRAPH, Point::ORIGIN + self.pan, 1.0);
        r.with_layer(GRAPH, |r| {
            let origin = Vector::new(GRAPH.x, GRAPH.y);
            r.draw_dots(GRAPH, Point::ORIGIN + origin + self.pan, STEP, 1.5, Color::from_rgb(0.4, 0.4, 0.4));
            r.with_translation(origin + self.pan, |r| {
                let mut lines = iced_tiny_skia::geometry::Frame::new(Rectangle::with_size(Size::new(5e3, 5e3)));
                for pair in self.cards.windows(2) {
                    let (a, b) = (pair[0].at, pair[1].at);
                    let path = Path::new(|p| {
                        p.move_to(a);
                        p.bezier_curve_to(Point::new(b.x, a.y), Point::new(a.x, b.y), b);
                    });
                    lines.stroke(&path, Stroke { line_join: LineJoin::Round, ..Stroke::default() }.with_color(Color::from_rgb(0.9, 0.5, 0.2)).with_width(2.0));
                }
                r.draw_geometry(lines.into_geometry());
                for card in &self.cards {
                    r.with_translation(card.at - Point::ORIGIN, |r| {
                        r.draw_geometry(Geometry::load(&card.shapes));
                        let icon = Rectangle { x: 110.0, y: 12.0, width: 16.0, height: 16.0 };
                        r.draw_svg(Svg::new(glyphs::handle("speaker").unwrap()).color(Color::WHITE), icon, icon);
                        let room = Rectangle::with_size(Size::new(140.0, 90.0));
                        r.fill_paragraph(&card.label, Point::new(12.0, 22.0), Color::WHITE, room);
                    });
                }
            });
        });
        r.with_layer(GRAPH, |r| {
            let at = self.cards[0].at + self.pan;
            let bar = Rectangle { x: at.x + 10.0, y: at.y + 110.0, width: self.meter, height: 4.0 };
            r.fill_quad(Quad { bounds: bar, ..Quad::default() }, Color::from_rgb(0.2, 0.9, 0.3));
        });
        r.with_layer(Rectangle { x: 500.0, y: 60.0, width: 100.0, height: 200.0 }, |r| {
            box_at(r, Rectangle { x: 510.0, y: 70.0, width: 80.0, height: 30.0 }, 8.0, Color::from_rgba(0.2, 0.2, 0.3, 0.8));
        });
        let text = Text {
            content: self.status.clone(),
            bounds: Size::new(200.0, 30.0),
            size: Pixels(13.0),
            line_height: LineHeight::default(),
            font: widgets::SANS,
            align_x: Alignment::Left,
            align_y: Vertical::Center,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        };
        let room = Rectangle { x: 8.0, y: 490.0, width: 200.0, height: 28.0 };
        r.fill_text(text, Point::new(10.0, 504.0), Color::WHITE, room);
        if let Some(row) = self.menu {
            r.with_layer(Rectangle { x: 300.0, y: 30.0, width: 220.0, height: 220.0 }, |r| {
                box_at(r, Rectangle { x: 310.0, y: 40.0, width: 160.0, height: 180.0 }, 8.0, Color::from_rgb(0.2, 0.2, 0.25));
                let bounds = Rectangle { x: 314.0, y: 46.0 + 32.0 * row as f32, width: 150.0, height: 30.0 };
                r.fill_quad(Quad { bounds, ..Quad::default() }, Color::from_rgb(0.4, 0.4, 0.5));
            });
        }
    }
}

fn differing(a: &[u8], b: &[u8], by: u8) -> usize {
    a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > by).count()
}

fn check(seed: u64, scale: f32, steps: u32) {
    let mut rng = Rng(seed);
    let mut world = World::new(&mut rng);
    let mut kept = Renderer::new(widgets::SANS, Pixels(16.0));
    let size = Size::new((VIEW.width as f32 * scale) as u32, (VIEW.height as f32 * scale) as u32);
    let mut picture = Picture::new(size);
    for step in 0..steps {
        world.draw(&mut kept);
        picture.update(&kept.recording.scene(), &mut kept.brush, scale, BACK);
        let mut afresh = Picture::new(size);
        afresh.update(&kept.recording.scene(), &mut kept.brush, scale, BACK);
        let (kept, fresh) = (picture.rgba(), afresh.rgba());
        let (some, strong) = (differing(&kept, &fresh, 8), differing(&kept, &fresh, 80));
        assert!(strong < 24 && some * 250 < kept.len(), "seed {seed}, scale {scale}, step {step}: {some} bytes differ, {strong} strongly");
        world.step(&mut rng, scale);
    }
}

#[test]
fn an_updated_picture_looks_like_a_fresh_one() {
    for (seed, scale) in [(11, 1.0), (12, 1.0), (21, 1.0), (13, 1.5), (14, 1.25)] {
        check(seed, scale, 40);
    }
}

#[test]
fn panning_repaints_only_the_edges() {
    let mut world = World::new(&mut Rng(5));
    let mut r = Renderer::new(widgets::SANS, Pixels(16.0));
    let mut picture = Picture::new(VIEW);
    let mut paint = |world: &World| {
        world.draw(&mut r);
        picture.update(&r.recording.scene(), &mut r.brush, 1.0, BACK)
    };
    paint(&world);
    assert!(paint(&world).is_empty());
    world.pan += Vector::new(5.0, 0.0);
    paint(&world);
    assert!(picture.painted() < 700 * 520 / 8, "{} pixels were painted", picture.painted());
}

#[test]
fn a_panel_hides_the_icon_and_label_under_it() {
    widgets::load_fonts();
    let mut r = Renderer::new(widgets::SANS, Pixels(16.0));
    let mut picture = Picture::new(VIEW);
    let whole = Rectangle::with_size(Size::new(700.0, 520.0));
    let spot = Rectangle { x: 100.0, y: 100.0, width: 16.0, height: 16.0 };
    let name = label("under");
    r.reset(whole);
    r.with_layer(whole, |r| {
        r.draw_svg(Svg::new(glyphs::handle("speaker").unwrap()).color(Color::WHITE), spot, spot);
        r.fill_paragraph(&name, Point::new(130.0, 108.0), Color::WHITE, whole);
    });
    r.with_layer(whole, |r| {
        let panel = Rectangle { x: 90.0, y: 80.0, width: 200.0, height: 60.0 };
        r.fill_quad(Quad { bounds: panel, border: Border { radius: 8.0.into(), ..Border::default() }, ..Quad::default() }, BACK);
    });
    picture.update(&r.recording.scene(), &mut r.brush, 1.0, BACK);
    let pixels = picture.rgba();
    assert!(pixels.chunks(4).all(|pixel| pixel == &pixels[..4]), "something shows through the panel");
}
