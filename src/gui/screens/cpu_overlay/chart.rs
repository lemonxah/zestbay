use iced::alignment::Vertical;
use iced::mouse;
use iced::widget::canvas::{self, Event, Frame, Geometry, LineCap, LineDash, LineJoin, Path, Stroke, Text};
use iced::widget::text::Alignment;
use iced::{Color, Pixels, Point, Rectangle, Renderer, Size, Theme};

use super::model::{GRID_VALUES, Hover, History, Plot, js_num};
use crate::gui::theme::{Colors, radius, size};
use crate::gui::widgets::{MONO, SANS, measure, text_width};

pub const PAD_LEFT: f32 = 16.0;
pub const PAD_RIGHT: f32 = 16.0;
pub const PAD_TOP: f32 = 12.0;
pub const PAD_BOTTOM: f32 = 8.0;

#[derive(Debug, Clone, Copy)]
pub enum ChartEvent {
    Resized(Plot),
    Moved(Point, Plot),
    Exited,
}

#[derive(Default)]
pub struct ChartState {
    size: Size,
    inside: bool,
}

pub struct Chart<'a> {
    pub colors: Colors,
    pub history: &'a History,
    pub hover: &'a Hover,
    pub view_t: f64,
    pub mouse_y: f32,
}

pub fn plot_for(bounds: Size) -> Plot {
    Plot {
        width: bounds.width - PAD_LEFT - PAD_RIGHT,
        height: bounds.height - PAD_TOP - PAD_BOTTOM,
    }
}

pub fn series_color(c: &Colors, slot: i32) -> Color {
    if slot >= 0 {
        c.chart_series
            .get(slot as usize)
            .copied()
            .unwrap_or(c.chart_other)
    } else {
        c.chart_other
    }
}

fn mono_text(content: String, position: Point, color: Color, align_x: Alignment, align_y: Vertical) -> Text {
    Text {
        content,
        position,
        color,
        size: Pixels(size::MONO),
        font: MONO,
        align_x,
        align_y,
        ..Text::default()
    }
}

impl canvas::Program<ChartEvent> for Chart<'_> {
    type State = ChartState;

    fn update(
        &self,
        state: &mut ChartState,
        event: &Event,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Option<canvas::Action<ChartEvent>> {
        let plot = plot_for(bounds.size());
        if state.size != bounds.size() {
            state.size = bounds.size();
            return Some(canvas::Action::publish(ChartEvent::Resized(plot)));
        }
        let area = Rectangle {
            x: bounds.x + PAD_LEFT,
            y: bounds.y + PAD_TOP,
            width: plot.width.max(0.0),
            height: plot.height.max(0.0),
        };
        match event {
            Event::Mouse(mouse::Event::CursorMoved { .. }) => match cursor.position_in(area) {
                Some(p) => {
                    state.inside = true;
                    Some(canvas::Action::publish(ChartEvent::Moved(p, plot)))
                }
                None if state.inside => {
                    state.inside = false;
                    Some(canvas::Action::publish(ChartEvent::Exited))
                }
                None => None,
            },
            Event::Mouse(mouse::Event::CursorLeft) if state.inside => {
                state.inside = false;
                Some(canvas::Action::publish(ChartEvent::Exited))
            }
            _ => None,
        }
    }

    fn draw(
        &self,
        _state: &ChartState,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        self.paint(&mut frame, plot_for(bounds.size()));
        vec![frame.into_geometry()]
    }
}

impl Chart<'_> {
    fn paint(&self, frame: &mut Frame, plot: Plot) {
        let c = &self.colors;
        let (ox, oy) = (PAD_LEFT, PAD_TOP);
        let (l, r, t, b) = (plot.left(), plot.right(), plot.top(), plot.bottom());
        if r <= l || b <= t {
            return;
        }
        let at = |x: f32, y: f32| Point::new(ox + x, oy + y);

        for (g, value) in GRID_VALUES.iter().enumerate() {
            let gy = plot.y_for(*value).round() + 0.5;
            let color = if g == GRID_VALUES.len() - 1 {
                c.chart_baseline
            } else {
                c.chart_grid
            };
            frame.stroke(
                &Path::line(at(l, gy), at(r, gy)),
                Stroke::default().with_color(color).with_width(1.0),
            );
            frame.fill_text(mono_text(
                format!("{}%", js_num(*value)),
                at(0.0, gy),
                c.text_muted,
                Alignment::Left,
                Vertical::Center,
            ));
        }

        for k in 0..=4 {
            let tx = l + k as f32 / 4.0 * (r - l);
            let align = match k {
                0 => Alignment::Left,
                4 => Alignment::Right,
                _ => Alignment::Center,
            };
            let label = if k == 4 {
                String::from("now")
            } else {
                format!("{} s", -60 + 15 * k)
            };
            frame.fill_text(mono_text(label, at(tx, plot.height), c.text_muted, align, Vertical::Bottom));
        }

        let now_t = self.history.now_t(self.view_t);
        let series = self.history.chart_series();
        let clip = Rectangle {
            x: ox + l,
            y: oy,
            width: r - l,
            height: plot.height,
        };
        frame.with_clip(clip, |frame| {
            for s in &series {
                let path = Path::new(|builder| {
                    let mut prev_t = -1.0;
                    for p in &s.points {
                        let point = at(plot.x_for(now_t, p.t), plot.y_for(p.v));
                        if prev_t < 0.0 || p.t - prev_t > super::model::GAP_MS {
                            builder.move_to(point);
                        } else {
                            builder.line_to(point);
                        }
                        prev_t = p.t;
                    }
                });
                frame.stroke(
                    &path,
                    Stroke::default()
                        .with_color(series_color(c, s.slot))
                        .with_width(2.0)
                        .with_line_join(LineJoin::Round)
                        .with_line_cap(LineCap::Round),
                );
            }
        });

        if !self.hover.active {
            return;
        }
        let hx = self.hover.x.round() + 0.5;
        frame.stroke(
            &Path::line(at(hx, t), at(hx, b)),
            Stroke {
                line_dash: LineDash {
                    segments: &[2.0, 3.0],
                    offset: 0,
                },
                ..Stroke::default().with_color(c.text_muted).with_width(1.0)
            },
        );
        for row in self.hover.rows.iter().rev() {
            let dot = Path::circle(at(self.hover.x, row.y), 4.0);
            frame.fill(&dot, series_color(c, row.slot));
            frame.stroke(&dot, Stroke::default().with_color(c.bg_surface).with_width(2.0));
        }

        self.paint_tip(frame, plot);
    }

    fn paint_tip(&self, frame: &mut Frame, plot: Plot) {
        let c = &self.colors;
        let hover = self.hover;
        let label_size = measure(&hover.label, MONO, size::MONO);
        let row_h = measure("Ag", SANS, size::MONO).height.max(measure("0", MONO, size::MONO).height).max(7.0);
        let name_w = |name: &str| text_width(name, SANS, size::MONO).max(120.0);
        let mut col_w = label_size.width;
        let mut col_h = label_size.height;
        for row in &hover.rows {
            col_w = col_w.max(7.0 + 6.0 + name_w(&row.name) + 6.0 + 48.0);
            col_h += 5.0 + row_h;
        }
        let tw = col_w + 20.0;
        let th = col_h + 16.0;
        let right = hover.x + 12.0;
        let tx = if right + tw <= plot.width {
            right
        } else {
            (hover.x - 12.0 - tw).max(0.0)
        };
        let ty = (self.mouse_y - th / 2.0).min(plot.height - th).max(0.0);
        let (x0, y0) = (PAD_LEFT + tx, PAD_TOP + ty);

        for index in 0..3 {
            let m = index as f32 * 3.0 + 2.0;
            let drop = c.shadow_menu_y * 0.4;
            let shadow = c.shadow_menu;
            frame.fill(
                &Path::rounded_rectangle(
                    Point::new(x0 - m, y0 - m + drop),
                    Size::new(tw + 2.0 * m, th + 2.0 * m - drop),
                    (radius::CONTROL + m).into(),
                ),
                Color {
                    a: shadow.a * (0.16 - index as f32 * 0.04),
                    ..shadow
                },
            );
        }
        let tip = Path::rounded_rectangle(Point::new(x0, y0), Size::new(tw, th), radius::CONTROL.into());
        frame.fill(&tip, if c.dark { c.bg_hover } else { c.bg_menu });
        frame.stroke(&tip, Stroke::default().with_color(c.border_strong).with_width(1.0));

        let cx = x0 + 10.0;
        let mut cy = y0 + 8.0;
        frame.fill_text(mono_text(
            hover.label.clone(),
            Point::new(cx, cy),
            c.text_muted,
            Alignment::Left,
            Vertical::Top,
        ));
        cy += label_size.height;
        for row in &hover.rows {
            cy += 5.0;
            frame.fill(
                &Path::circle(Point::new(cx + 3.5, cy + row_h / 2.0), 3.5),
                series_color(c, row.slot),
            );
            let nw = name_w(&row.name);
            frame.fill_text(Text {
                content: row.name.clone(),
                position: Point::new(cx + 13.0, cy + row_h / 2.0),
                color: c.text_primary,
                size: Pixels(size::MONO),
                font: SANS,
                align_y: Vertical::Center,
                ..Text::default()
            });
            frame.fill_text(mono_text(
                row.text.clone(),
                Point::new(cx + 13.0 + nw + 6.0 + 48.0, cy + row_h / 2.0),
                c.text_primary,
                Alignment::Right,
                Vertical::Center,
            ));
            cy += row_h;
        }
    }
}
