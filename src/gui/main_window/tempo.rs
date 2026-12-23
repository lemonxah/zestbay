use iced::alignment::Vertical;
use iced::widget::{button, column, container, mouse_area, opaque, pin, row, space, stack, text};
use iced::{Border, Length, Padding};
use crate::gui::Element;

use super::field_watch::watch;
use super::{style, Msg};
use crate::gui::screen::{Cx, Vcx};
use crate::gui::theme::{dim, radius, size, Colors};
use crate::gui::widgets::{self, sans, MEDIUM, SANS, SEMIBOLD};
use crate::gui::backend::shown::Status;

pub const POPUP_WIDTH: f32 = 264.0;
pub const SIGNATURES: [&str; 7] = ["2/4", "3/4", "4/4", "5/4", "6/8", "7/8", "12/8"];
const BPM_RANGE: std::ops::RangeInclusive<f64> = 20.0..=400.0;
const FIELD_ID: &str = "main-tempo-bpm";

#[derive(Debug, Clone)]
pub enum TempoMsg {
    Toggle,
    Dismiss,
    Step(f64),
    Text(String),
    Submit,
    Focus(bool),
    Tap,
    Signature(&'static str),
    Follow(bool),
}

#[derive(Default)]
pub struct Tempo {
    pub open: bool,
    text: String,
    focused: bool,
}

pub fn bpm_text(v: f64) -> String {
    let r = (v * 10.0 + 0.5).floor() / 10.0;
    if r % 1.0 == 0.0 {
        format!("{r:.0}")
    } else {
        format!("{r:.1}")
    }
}

pub fn bpm_input_ok(text: &str) -> bool {
    let mut parts = text.splitn(2, '.');
    let whole = parts.next().unwrap_or("");
    let frac = parts.next();
    if !whole.chars().all(|c| c.is_ascii_digit()) || whole.len() > 3 {
        return false;
    }
    match frac {
        Some(f) => f.len() <= 1 && f.chars().all(|c| c.is_ascii_digit()),
        None => true,
    }
}

pub fn bpm_accept(text: &str) -> Option<f64> {
    if !bpm_input_ok(text) || text.is_empty() || text == "." {
        return None;
    }
    let v: f64 = text.parse().ok()?;
    BPM_RANGE.contains(&v).then_some(v)
}

pub fn parse_signature(sig: &str) -> Option<(i32, i32)> {
    let (a, b) = sig.split_once('/')?;
    Some((a.trim().parse().ok()?, b.trim().parse().ok()?))
}

pub struct Shown {
    pub graph_tempo: bool,
    pub following: bool,
    pub bpm: f64,
    pub beats: i32,
    pub unit: i32,
}

pub fn shown(status: &Status) -> Shown {
    let graph_tempo = status.graph_tempo_bpm > 0.0 && status.active_plugin_count > 0;
    let following = status.tempo_follow_graph && graph_tempo;
    if following {
        Shown {
            graph_tempo,
            following,
            bpm: status.graph_tempo_bpm,
            beats: status.graph_tempo_beats_per_bar,
            unit: status.graph_tempo_beat_unit,
        }
    } else {
        Shown {
            graph_tempo,
            following,
            bpm: status.tempo_bpm,
            beats: status.tempo_beats_per_bar,
            unit: status.tempo_beat_unit,
        }
    }
}

pub fn label(s: &Shown) -> String {
    format!("{} BPM \u{b7} {}/{}", bpm_text(s.bpm), s.beats, s.unit)
}

pub fn caption(status: &Status) -> String {
    let s = shown(status);
    let transport = match status.graph_transport {
        1 => Some("stopped"),
        2 => Some("playing"),
        _ => None,
    };
    if let Some(state) = transport.filter(|_| status.active_plugin_count > 0) {
        return match (status.tempo_follow_graph, s.graph_tempo) {
            (true, true) => format!(
                "Plugins follow the transport ({state}) at {} BPM, {}/{} from the graph.",
                bpm_text(status.graph_tempo_bpm),
                status.graph_tempo_beats_per_bar,
                status.graph_tempo_beat_unit
            ),
            (true, false) => format!("Plugins follow the transport ({state}) at the tempo above."),
            (false, _) => format!("Another app runs the transport ({state}); plugins ignore it."),
        };
    }
    if !s.graph_tempo {
        "Only used when another app sets a tempo or runs the transport on the PipeWire graph.".to_string()
    } else if s.following {
        format!(
            "Plugins follow {} BPM, {}/{} from the graph.",
            bpm_text(status.graph_tempo_bpm),
            status.graph_tempo_beats_per_bar,
            status.graph_tempo_beat_unit
        )
    } else {
        format!(
            "The graph has {} BPM; plugins use the tempo above instead.",
            bpm_text(status.graph_tempo_bpm)
        )
    }
}

fn set_bpm(v: f64, cx: &mut Cx) {
    if !v.is_finite() {
        return;
    }
    let beats = cx.shown.status.tempo_beats_per_bar;
    let unit = cx.shown.status.tempo_beat_unit;
    cx.ctl().change_tempo(v, beats, unit);
}

impl Tempo {
    pub fn focused(&self) -> bool {
        self.open && self.focused
    }

    pub fn close(&mut self) {
        self.open = false;
        self.focused = false;
    }

    pub fn update(&mut self, msg: TempoMsg, cx: &mut Cx) {
        match msg {
            TempoMsg::Toggle => {
                if self.open {
                    self.close();
                } else {
                    self.open = true;
                    self.focused = false;
                    self.text = bpm_text(cx.shown.status.tempo_bpm);
                }
            }
            TempoMsg::Dismiss => self.close(),
            TempoMsg::Step(delta) => {
                let bpm = cx.shown.status.tempo_bpm;
                set_bpm(bpm + delta, cx);
                if self.focused {
                    self.text = bpm_text((bpm + delta).clamp(*BPM_RANGE.start(), *BPM_RANGE.end()));
                }
            }
            TempoMsg::Text(t) => {
                if bpm_input_ok(&t) {
                    self.text = t;
                }
            }
            TempoMsg::Submit => {
                if let Some(v) = bpm_accept(&self.text) {
                    set_bpm(v, cx);
                }
            }
            TempoMsg::Focus(on) => {
                if on && !self.focused {
                    self.text = bpm_text(cx.shown.status.tempo_bpm);
                }
                if !on
                    && self.focused
                    && self.text != bpm_text(cx.shown.status.tempo_bpm)
                    && let Some(v) = bpm_accept(&self.text)
                {
                    set_bpm(v, cx);
                }
                self.focused = on;
            }
            TempoMsg::Tap => {
                cx.ctl().tap_tempo();
            }
            TempoMsg::Signature(sig) => {
                if let Some((beats, unit)) = parse_signature(sig) {
                    let bpm = cx.shown.status.tempo_bpm;
                    cx.ctl().change_tempo(bpm, beats, unit);
                }
            }
            TempoMsg::Follow(on) => cx.ctl().follow_graph_tempo(on),
        }
    }

    pub fn button<'a>(&self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let s = shown(&vcx.shown.status);
        let b = widgets::button(c, label(&s))
            .trailing("chevronDown")
            .text_color(if s.following { c.accent } else { c.text_primary })
            .on_press(Msg::Tempo(TempoMsg::Toggle));
        if self.open {
            b.into()
        } else {
            b.tooltip(if s.following {
                "Tempo plugins sync to, set by another app on the PipeWire graph"
            } else {
                "Tempo plugins sync to"
            })
            .into()
        }
    }

    pub fn popup<'a>(&'a self, vcx: &Vcx<'a>, x: f32, y: f32) -> Element<'a, Msg> {
        let c = vcx.colors;
        let status = &vcx.shown.status;
        let shown_text = if self.focused { self.text.clone() } else { bpm_text(status.tempo_bpm) };
        let field = widgets::value_field(c, &shown_text)
            .id(FIELD_ID)
            .width(70)
            .align_x(iced::alignment::Horizontal::Center)
            .on_input(|t| Msg::Tempo(TempoMsg::Text(t)))
            .on_submit(Msg::Tempo(TempoMsg::Submit));
        let field = watch(field)
            .on_focus(|on| Msg::Tempo(TempoMsg::Focus(on)))
            .on_escape(Msg::Tempo(TempoMsg::Dismiss))
            .on_arrows(Msg::Tempo(TempoMsg::Step(1.0)), Msg::Tempo(TempoMsg::Step(-1.0)));
        let bpm_row = row![
            widgets::icon_button(c, "minus").compact().on_press(Msg::Tempo(TempoMsg::Step(-1.0))),
            field,
            widgets::icon_button(c, "plus").compact().on_press(Msg::Tempo(TempoMsg::Step(1.0))),
            text("BPM").size(size::BODY).font(SANS).color(c.text_muted),
            space::horizontal(),
            widgets::button(c, "Tap")
                .compact()
                .tooltip("Click on each beat to set the tempo")
                .on_press(Msg::Tempo(TempoMsg::Tap)),
        ]
        .spacing(6)
        .align_y(Vertical::Center);
        let current = format!("{}/{}", status.tempo_beats_per_bar, status.tempo_beat_unit);
        let mut grid = column![].spacing(4);
        for chunk in SIGNATURES.chunks(4) {
            let mut line = row![].spacing(4);
            for sig in chunk {
                let primary = *sig == current;
                let fg = if primary { c.text_on_accent } else { c.text_primary };
                let weight = if primary { SEMIBOLD } else { MEDIUM };
                line = line.push(
                    button(
                        container(text(*sig).size(size::BUTTON).font(sans(weight)).color(fg))
                            .center_x(Length::Fill)
                            .center_y(dim::COMPACT_BUTTON_HEIGHT),
                    )
                    .padding(0)
                    .width(Length::FillPortion(1))
                    .height(dim::COMPACT_BUTTON_HEIGHT)
                    .style(style::ghost(c, primary, radius::SMALL))
                    .on_press(Msg::Tempo(TempoMsg::Signature(sig))),
                );
            }
            for _ in chunk.len()..4 {
                line = line.push(space().width(Length::FillPortion(1)));
            }
            grid = grid.push(line);
        }
        let follow = row![
            text("Follow tempo and transport from other apps")
                .size(size::BODY)
                .font(SANS)
                .color(c.text_primary)
                .width(Length::Fill),
            widgets::switch(
                c,
                status.tempo_follow_graph,
                None,
                Some(|on| Msg::Tempo(TempoMsg::Follow(on))),
                true
            ),
        ]
        .spacing(8)
        .align_y(Vertical::Center);
        let body = column![
            widgets::section_label(c, "Plugin tempo"),
            bpm_row,
            grid,
            widgets::divider(c, false, false),
            follow,
            text(caption(status)).size(size::CAPTION).font(SANS).color(c.text_muted).width(Length::Fill),
        ]
        .spacing(10)
        .width(Length::Fill);
        let panel = container(body)
            .padding(Padding::new(14.0))
            .width(POPUP_WIDTH)
            .style(move |_| popup_style(c));
        stack![
            mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Msg::Tempo(TempoMsg::Dismiss))
                .on_right_press(Msg::Tempo(TempoMsg::Dismiss)),
            pin(opaque(panel)).x(x).y(y),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

fn popup_style(c: Colors) -> container::Style {
    container::Style {
        background: Some(c.bg_menu.into()),
        border: Border {
            color: c.border_strong,
            width: 1.0,
            radius: radius::CARD.into(),
        },
        text_color: Some(c.text_primary),
        ..container::Style::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bpm_text_drops_whole_decimals() {
        assert_eq!(bpm_text(120.0), "120");
        assert_eq!(bpm_text(97.5), "97.5");
        assert_eq!(bpm_text(97.54), "97.5");
        assert_eq!(bpm_text(97.96), "98");
        assert_eq!(bpm_text(140.05), "140.1");
    }

    #[test]
    fn labels_show_tempo_and_signature() {
        let s = Shown { graph_tempo: false, following: false, bpm: 120.0, beats: 4, unit: 4 };
        assert_eq!(label(&s), "120 BPM \u{b7} 4/4");
        let s = Shown { graph_tempo: true, following: true, bpm: 140.0, beats: 7, unit: 8 };
        assert_eq!(label(&s), "140 BPM \u{b7} 7/8");
    }

    #[test]
    fn typed_tempo_is_validated() {
        assert!(bpm_input_ok(""));
        assert!(bpm_input_ok("132"));
        assert!(bpm_input_ok("97.5"));
        assert!(!bpm_input_ok("97.55"));
        assert!(!bpm_input_ok("1a"));
        assert!(!bpm_input_ok("1000"));
        assert_eq!(bpm_accept("132"), Some(132.0));
        assert_eq!(bpm_accept("19"), None);
        assert_eq!(bpm_accept("401"), None);
        assert_eq!(bpm_accept(""), None);
        assert_eq!(bpm_accept("400"), Some(400.0));
    }

    #[test]
    fn signatures_parse() {
        assert_eq!(parse_signature("7/8"), Some((7, 8)));
        assert_eq!(parse_signature("12/8"), Some((12, 8)));
        assert_eq!(parse_signature("x"), None);
    }
}
