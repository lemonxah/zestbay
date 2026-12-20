use std::fmt::Write;

use iced::widget::{column, container, row, space, text};
use iced::{Length, Padding};
use crate::gui::Element;

use super::Msg;
use crate::gui::graph::redraw::{Report, OFTEN};
use crate::gui::theme::{radius, size, Colors};
use crate::gui::widgets::{self, MEDIUM, MONO, SANS, sans};
use crate::renderer::Card;

const WIDTH: f32 = 330.0;

pub fn drawn_by(software: bool, fell_back: bool, card: Option<&Card>, why: Option<&str>) -> String {
    match (software, card) {
        (true, _) if fell_back => match why {
            Some(why) => format!("CPU, because the GPU could not start. {why}"),
            None => "CPU, because the GPU could not start".into(),
        },
        (true, _) => "CPU".into(),
        (false, None) => "GPU".into(),
        (false, Some(card)) if card.software => format!("CPU, through the software driver {}", card.name),
        (false, Some(card)) => format!("GPU: {} ({} {})", card.name, card.backend, card.driver),
    }
}

fn rows(report: &Report) -> [(&'static str, Vec<(&'static str, f32)>); 2] {
    let causes = report.causes.iter().map(|(cause, rate)| (cause.label(), *rate)).collect();
    [("Why it redrew, per second", causes), ("What changed, per second", report.parts.clone())]
}

fn issues(report: &Report, gpu_missing: bool) -> Vec<String> {
    let stuck = gpu_missing.then(|| "GPU is chosen, but the CPU does the drawing.".to_string());
    stuck.into_iter().chain(report.issues()).collect()
}

pub fn as_text(report: &Report, drawn_by: &str, gpu_missing: bool) -> String {
    let mut out = format!(
        "ZestBay {}\nDrawn by: {drawn_by}\nRedraws per second: {:.1}\n",
        env!("CARGO_PKG_VERSION"),
        report.frames
    );
    for issue in issues(report, gpu_missing) {
        let _ = writeln!(out, "Issue: {issue}");
    }
    for (title, list) in rows(report) {
        let _ = writeln!(out, "{title}:");
        for (name, rate) in list {
            let _ = writeln!(out, "  {rate:.1} {name}");
        }
    }
    out
}

pub fn view<'a>(c: Colors, report: &Report, drawn_by: &str, gpu_missing: bool) -> Element<'a, Msg> {
    let line = |name: String, rate: f32| {
        row![
            text(name).size(size::CAPTION).font(SANS).color(c.text_secondary),
            space::horizontal(),
            text(format!("{rate:.1}")).size(size::CAPTION).font(MONO).color(if rate >= OFTEN { c.logo_orange } else { c.text_primary }),
        ]
    };
    let title = |name: &'static str| text(name).size(size::CAPTION).font(sans(MEDIUM)).color(c.text_muted);
    let mut body = column![
        row![
            text(format!("{:.1} redraws per second", report.frames)).size(size::BODY).font(sans(MEDIUM)).color(c.text_primary),
            space::horizontal(),
            widgets::button(c, "Copy").compact().on_press(Msg::CopyRedraws),
        ]
        .align_y(iced::alignment::Vertical::Center),
        text(format!("Drawn by {drawn_by}")).size(size::CAPTION).font(SANS).color(c.text_secondary),
    ]
    .spacing(6);
    for issue in issues(report, gpu_missing) {
        body = body.push(text(issue).size(size::CAPTION).font(sans(MEDIUM)).color(c.logo_orange));
    }
    for (name, list) in rows(report).into_iter().filter(|(_, list)| !list.is_empty()) {
        body = body.push(space().height(2)).push(title(name));
        for (what, rate) in list {
            body = body.push(line(what.to_string(), rate));
        }
    }
    let panel = container(body)
        .width(WIDTH)
        .padding(12)
        .style(widgets::rounded_style(c.bg_tooltip, c.border_strong, radius::CARD));
    container(panel)
        .padding(Padding { top: 12.0, left: 12.0, right: 0.0, bottom: 0.0 })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gui::graph::redraw::Cause;

    #[test]
    fn the_text_names_what_really_draws() {
        let card = |software| Card {
            name: "Radeon".into(),
            driver: "radv".into(),
            backend: "Vulkan".into(),
            software,
        };
        assert_eq!(drawn_by(false, false, Some(&card(false)), None), "GPU: Radeon (Vulkan radv)");
        assert_eq!(drawn_by(false, false, Some(&card(true)), None), "CPU, through the software driver Radeon");
        assert_eq!(drawn_by(true, true, Some(&card(false)), None), "CPU, because the GPU could not start");
        assert!(drawn_by(true, true, None, Some("No driver.")).ends_with("start. No driver."));
        assert_eq!(drawn_by(true, false, None, None), "CPU");
        let report = Report { frames: 31.04, causes: vec![(Cause::Flow, 30.0)], ..Report::default() };
        let text = as_text(&report, "CPU", true);
        assert!(text.contains("Issue: GPU is chosen") && text.contains("Issue: Moving sound"), "{text}");
        assert!(text.contains("Redraws per second: 31.0\n") && text.contains("  30.0 Moving sound\n"), "{text}");
    }
}
