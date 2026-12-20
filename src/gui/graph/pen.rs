use std::cell::RefCell;
use std::ops::{Deref, DerefMut};

use iced::advanced::graphics::text::Paragraph;
use iced::advanced::text::{self, Alignment, LineHeight, Paragraph as _, Renderer as _, Shaping, Wrapping};
use iced::alignment::Vertical;
use iced::widget::canvas::Text;
use crate::gui::{Cache, Frame};
use iced::{Color, Font, Pixels, Point, Rectangle, Size};

const ROOMY: Size = Size::new(100_000.0, 100_000.0);

#[derive(Debug)]
pub struct Word {
    letters: Paragraph,
    corner: Point,
    color: Color,
}

impl Word {
    fn new(content: &str, at: Point, font: Font, size: f32, color: Color, align: Alignment) -> Self {
        let letters = Paragraph::with_text(text::Text {
            content,
            bounds: ROOMY,
            size: Pixels(size),
            line_height: LineHeight::default(),
            font,
            align_x: Alignment::Left,
            align_y: Vertical::Top,
            shaping: Shaping::Advanced,
            wrapping: Wrapping::None,
        });
        let room = letters.min_bounds();
        let left = match align {
            Alignment::Center => room.width / 2.0,
            Alignment::Right => room.width,
            _ => 0.0,
        };
        Self { letters, corner: Point::new(at.x - left, at.y - room.height / 2.0), color }
    }

    pub fn write(&self, renderer: &mut crate::gui::Renderer) {
        let room = Rectangle::new(self.corner, self.letters.min_bounds()).expand(self.letters.min_bounds().height);
        renderer.fill_paragraph(&self.letters, self.corner, self.color, room);
    }
}

#[derive(Default)]
pub struct Ink {
    pub shapes: Cache,
    pub words: RefCell<Vec<Word>>,
}

pub struct Pen<'a> {
    pub frame: &'a mut Frame,
    pub words: Option<&'a mut Vec<Word>>,
    pub corner: Point,
    pub zoom: f32,
}

impl Deref for Pen<'_> {
    type Target = Frame;

    fn deref(&self) -> &Frame {
        self.frame
    }
}

impl DerefMut for Pen<'_> {
    fn deref_mut(&mut self) -> &mut Frame {
        self.frame
    }
}

impl Pen<'_> {
    pub fn put_text(&mut self, content: &str, at: Point, font: Font, size: f32, color: Color, align: Alignment) {
        if content.is_empty() {
            return;
        }
        if let Some(words) = &mut self.words {
            let at = Point::new((at.x - self.corner.x) * self.zoom, (at.y - self.corner.y) * self.zoom);
            words.push(Word::new(content, at, font, size * self.zoom, color, align));
            return;
        }
        self.frame.fill_text(Text {
            content: content.to_string(),
            position: at,
            max_width: f32::INFINITY,
            color,
            size: Pixels(size),
            font,
            align_x: align,
            align_y: Vertical::Center,
            shaping: Shaping::Advanced,
            ..Text::default()
        });
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::pin::pin;
    use std::task::{Context, Poll, Waker};

    use iced::Vector;
    use iced::advanced::Renderer as _;
    use iced::advanced::graphics::geometry::Renderer as _;
    use iced::advanced::renderer::Headless;

    use super::*;
    use crate::gui::widgets;

    const VIEW: Size = Size::new(400.0, 120.0);

    fn picture(as_words: bool) -> Vec<u8> {
        let mut future = pin!(crate::gui::Renderer::new(widgets::SANS, 16.0.into(), Some("tiny-skia")));
        let Poll::Ready(Some(mut renderer)) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) else {
            panic!("the software renderer could not start");
        };
        let (pan, zoom) = (Vector::new(30.0, 4.0), 0.86);
        renderer.reset(Rectangle::with_size(VIEW));
        renderer.with_layer(Rectangle::with_size(VIEW), |r| {
            r.with_translation(Vector::new(11.0, 23.0), |r| {
                let mut words = Vec::new();
                let mut frame = Frame::new(r, VIEW);
                frame.translate(pan);
                frame.scale(zoom);
                let mut pen = Pen { frame: &mut frame, words: as_words.then_some(&mut words), corner: Point::ORIGIN, zoom };
                for (i, align) in [Alignment::Left, Alignment::Center, Alignment::Right].into_iter().enumerate() {
                    let at = Point::new(150.0, 20.0 + 30.0 * i as f32);
                    pen.put_text("A label of many words", at, widgets::SANS, 14.0, Color::WHITE, align);
                }
                let geometry = frame.into_geometry();
                r.draw_geometry(geometry);
                r.with_translation(pan, |r| words.iter().for_each(|word| word.write(r)));
            });
        });
        renderer.screenshot(Size::new(400, 120), 1.0, Color::BLACK)
    }

    fn lit(picture: &[u8]) -> [BTreeSet<usize>; 2] {
        let row = VIEW.width as usize;
        let bright = picture.chunks(4).enumerate().filter(|(_, p)| p[0] > 128).map(|(i, _)| i);
        [bright.clone().map(|i| i % row).collect(), bright.map(|i| i / row).collect()]
    }

    #[test]
    fn words_look_like_text_drawn_in_the_canvas() {
        widgets::load_fonts();
        let [columns, rows] = lit(&picture(true));
        let [old_columns, old_rows] = lit(&picture(false));
        assert!(columns.len() > 150);
        assert!(columns.symmetric_difference(&old_columns).count() < 20, "{columns:?} {old_columns:?}");
        assert!(rows.len().abs_diff(old_rows.len()) <= 2 && rows.first() == old_rows.first(), "{rows:?} {old_rows:?}");
    }
}
