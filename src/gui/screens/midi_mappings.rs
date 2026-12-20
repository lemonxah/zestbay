use iced::alignment::{Horizontal, Vertical};
use iced::keyboard::{key::Named, Key, Modifiers};
use iced::widget::{column, container, row, text};
use iced::{window, Length, Padding, Size, Subscription, Task};
use crate::gui::Element;
use serde_json::Value;

use super::plugin_params::hooks::focus_watch;
use crate::gui::backend::shown::parse;
use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::gui::theme::{dim, size};
use crate::gui::widgets::{self, Tone, MEDIUM, MONO, SANS};
use crate::ui::controller::UiSignal;

#[derive(Debug, Clone)]
pub enum Msg {
    Filter(String),
    Escape,
    Remove(u64, u32),
    Noop,
}

#[derive(Default)]
pub struct State {
    mappings: Vec<Value>,
    filter: String,
}

fn number_text(v: &Value) -> String {
    match (v.as_i64(), v.as_u64(), v.as_f64()) {
        (Some(i), _, _) => i.to_string(),
        (_, Some(u), _) => u.to_string(),
        (_, _, Some(f)) => format!("{f}"),
        _ => match v {
            Value::String(s) => s.clone(),
            Value::Bool(b) => b.to_string(),
            _ => String::new(),
        },
    }
}

fn source_text(src: &Value) -> String {
    let kind = if src.get("message_type").and_then(Value::as_str) == Some("Note") {
        "Note "
    } else {
        "CC "
    };
    let num = match src.get("cc") {
        None | Some(Value::Null) => "?".to_string(),
        Some(v) => number_text(v),
    };
    let ch = match src.get("channel") {
        None | Some(Value::Null) => "any ch".to_string(),
        Some(v) => match v.as_f64() {
            Some(f) => format!("ch {}", number_text(&serde_json::json!(f + 1.0))),
            None => format!("ch {}1", number_text(v)),
        },
    };
    format!("{kind}{num} \u{00b7} {ch}")
}

fn str_field(v: &Value, key: &str) -> String {
    v.get(key).and_then(Value::as_str).unwrap_or_default().to_string()
}

fn empty_object() -> &'static Value {
    static EMPTY: std::sync::OnceLock<Value> = std::sync::OnceLock::new();
    EMPTY.get_or_init(|| Value::Object(Default::default()))
}

fn source_of(m: &Value) -> &Value {
    m.get("source").filter(|s| s.is_object()).unwrap_or(empty_object())
}

fn target_of(m: &Value) -> &Value {
    m.get("target").filter(|s| s.is_object()).unwrap_or(empty_object())
}

fn compute_filter(list: &[Value], text: &str) -> Vec<usize> {
    let q = text.trim().to_lowercase();
    list.iter()
        .enumerate()
        .filter(|(_, m)| {
            if q.is_empty() {
                return true;
            }
            let src = source_of(m);
            let hay = format!(
                "{} {} {}",
                str_field(m, "label"),
                str_field(src, "device_name"),
                source_text(src)
            )
            .to_lowercase();
            hay.contains(&q)
        })
        .map(|(i, _)| i)
        .collect()
}

fn mapping_label(m: &Value) -> String {
    let label = str_field(m, "label");
    if !label.is_empty() {
        return label;
    }
    let target = target_of(m);
    let part = |k: &str| match target.get(k) {
        None => "?".to_string(),
        Some(v) => number_text(v),
    };
    format!("Instance {} port {}", part("instance_id"), part("port_index"))
}

fn mode_text(m: &Value) -> &'static str {
    match m.get("mode").and_then(Value::as_str) {
        Some("Toggle") => "Toggle",
        Some("Momentary") => "Momentary",
        _ => "Continuous",
    }
}

fn count_text(total: usize, filtered: usize, filter: &str) -> String {
    let noun = format!("{total} mapping{}", if total != 1 { "s" } else { "" });
    if filter.trim().is_empty() {
        noun
    } else {
        format!("{filtered} of {noun}")
    }
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(680.0, 560.0), Size::new(480.0, 340.0))
    }

    pub fn title(&self) -> String {
        String::from("MIDI Mappings")
    }

    fn load(&mut self, cx: &mut Cx) {
        cx.ask(|ctl| parse(&ctl.get_midi_mappings_json()), |state: &mut Self, mappings, _| state.mappings = mappings);
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.load(cx);
        Task::none()
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {}

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Filter(text) => self.filter = text,
            Msg::Noop => {}
            Msg::Escape => cx.act(Action::Close(Window::MidiMappings)),
            Msg::Remove(instance, port) => cx.ctl().remove_midi_mapping_for_param(instance, port),
        }
        Task::none()
    }

    pub fn signal(&mut self, signal: &UiSignal, cx: &mut Cx) {
        if matches!(
            signal,
            UiSignal::MidiMappingAdded(_) | UiSignal::MidiMappingRemoved { .. }
        ) {
            self.load(cx);
        }
    }

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if *key == Key::Named(Named::Escape) {
            cx.act(Action::Close(Window::MidiMappings));
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        Subscription::none()
    }

    fn row<'a>(&'a self, vcx: &Vcx<'a>, m: &'a Value, last: bool) -> Element<'a, Msg> {
        let c = vcx.colors;
        let src = source_of(m);
        let target = target_of(m);
        let device = {
            let d = str_field(src, "device_name");
            if d.is_empty() { "Unknown device".to_string() } else { d }
        };
        let label = mapping_label(m);
        let source = source_text(src);
        let texts = column![
            elided(label, widgets::sans(MEDIUM), size::BODY, c.text_primary),
            row![
                text(source)
                    .font(MONO)
                    .size(size::MONO)
                    .color(c.text_secondary)
                    .wrapping(text::Wrapping::None),
                text("\u{00b7}")
                    .font(MONO)
                    .size(size::MONO)
                    .color(c.text_muted),
                container(elided(device, MONO, size::MONO, c.text_muted)).width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Vertical::Center),
        ]
        .spacing(3)
        .width(Length::Fill);
        let remove = match (
            target.get("instance_id").and_then(Value::as_u64),
            target.get("port_index").and_then(Value::as_u64).and_then(|p| u32::try_from(p).ok()),
        ) {
            (Some(i), Some(p)) => Some(Msg::Remove(i, p)),
            _ => None,
        };
        let trash = widgets::button(c, "")
            .icon("trash")
            .compact()
            .width(28)
            .height(28.0)
            .on_press(remove.unwrap_or(Msg::Noop))
            .tooltip("Remove this mapping");
        let line = row![
            texts,
            widgets::badge(c, mode_text(m), Tone::Neutral, false),
            trash
        ]
        .spacing(12)
        .align_y(Vertical::Center);
        let mut cell = column![container(line)
            .padding(Padding::from([0.0, dim::CARD_PADDING]))
            .center_y(dim::ROW_RULE - if last { 0.0 } else { 1.0 })
            .width(Length::Fill)]
        .width(Length::Fill);
        if !last {
            cell = cell.push(widgets::divider(c, false, false));
        }
        cell.into()
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        let c = vcx.colors;
        let filtered = compute_filter(&self.mappings, &self.filter);
        let input = widgets::search_input(c, "Filter mappings", &self.filter, false).on_input(Msg::Filter);
        let filter_row = row![
            container(focus_watch(
                widgets::search_field(c, input, false),
                |_| Msg::Noop,
                Some(Msg::Escape),
            ))
            .width(Length::Fill),
            text(count_text(self.mappings.len(), filtered.len(), &self.filter))
                .font(MONO)
                .size(size::MONO)
                .color(c.text_muted)
                .wrapping(text::Wrapping::None),
        ]
        .spacing(12)
        .align_y(Vertical::Center);
        let inner: Element<'a, Msg> = if filtered.is_empty() {
            let message = if self.mappings.is_empty() {
                "No MIDI mappings yet.".to_string()
            } else {
                format!("No mappings match \u{201c}{}\u{201d}.", self.filter.trim())
            };
            container(
                text(message)
                    .size(size::BODY)
                    .font(SANS)
                    .color(c.text_muted)
                    .align_x(Horizontal::Center)
                    .width(Length::Fill),
            )
            .padding(Padding::from([0.0, dim::DIALOG_PADDING]))
            .center(Length::Fill)
            .into()
        } else {
            let mut list = column![].width(Length::Fill);
            let count = filtered.len();
            for (n, i) in filtered.into_iter().enumerate() {
                list = list.push(self.row(vcx, &self.mappings[i], n + 1 == count));
            }
            widgets::scroll(c, list)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        };
        let card = container(inner)
            .padding(1)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(widgets::card_style(c));
        let content = column![
            widgets::dialog_header(
                c,
                "MIDI mappings",
                "Connect your MIDI controller to the plugin's MIDI input in the graph, then use the MIDI button in Plugin Parameters to learn a mapping.",
                None,
            ),
            filter_row,
            card,
        ]
        .spacing(16)
        .width(Length::Fill)
        .height(Length::Fill);
        widgets::window_body(c, container(content).padding(dim::DIALOG_PADDING))
    }
}

fn elided<'a>(content: String, font: iced::Font, px: f32, color: iced::Color) -> Element<'a, Msg> {
    iced::widget::responsive(move |bounds| {
        text(widgets::elide(&content, font, px, bounds.width))
            .font(font)
            .size(px)
            .color(color)
            .wrapping(text::Wrapping::None)
            .into()
    })
    .height(Length::Shrink)
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mappings() -> Vec<Value> {
        serde_json::from_str(
            r#"[
                {"source":{"device_name":"nanoKONTROL","channel":0,"cc":7,"message_type":"Cc"},"target":{"instance_id":3,"port_index":2},"mode":"Continuous","label":"EQ > Gain"},
                {"source":{"device_name":"Pads","channel":null,"cc":36,"message_type":"Note"},"target":{"instance_id":4,"port_index":1},"mode":"Toggle","label":""}
            ]"#,
        )
        .unwrap()
    }

    #[test]
    fn source_texts() {
        let list = mappings();
        assert_eq!(source_text(source_of(&list[0])), "CC 7 \u{00b7} ch 1");
        assert_eq!(source_text(source_of(&list[1])), "Note 36 \u{00b7} any ch");
        assert_eq!(source_text(&serde_json::json!({})), "CC ? \u{00b7} any ch");
    }

    #[test]
    fn labels_fall_back_to_target() {
        let list = mappings();
        assert_eq!(mapping_label(&list[0]), "EQ > Gain");
        assert_eq!(mapping_label(&list[1]), "Instance 4 port 1");
        assert_eq!(mapping_label(&serde_json::json!({})), "Instance ? port ?");
        assert_eq!(mode_text(&list[0]), "Continuous");
        assert_eq!(mode_text(&list[1]), "Toggle");
    }

    #[test]
    fn filter_searches_label_device_and_source() {
        let list = mappings();
        assert_eq!(compute_filter(&list, ""), vec![0, 1]);
        assert_eq!(compute_filter(&list, "  gain "), vec![0]);
        assert_eq!(compute_filter(&list, "pads"), vec![1]);
        assert_eq!(compute_filter(&list, "note 36"), vec![1]);
        assert_eq!(compute_filter(&list, "any ch"), vec![1]);
        assert!(compute_filter(&list, "zzz").is_empty());
    }

    #[test]
    fn counts() {
        assert_eq!(count_text(1, 1, ""), "1 mapping");
        assert_eq!(count_text(2, 1, " x "), "1 of 2 mappings");
        assert_eq!(count_text(0, 0, "  "), "0 mappings");
    }
}
