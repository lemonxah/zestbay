use iced::widget::{column, text};
use iced::Length;
use crate::gui::Element;
use serde::Deserialize;

use super::field_watch::watch;
use super::Msg;
use crate::gui::theme::{size, Colors};
use crate::gui::widgets::{self, DialogSpec, SANS};

pub const NEW_SESSION_ID: &str = "main-new-session-name";
const ERROR_LIMIT: usize = 4000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    SwitchSession,
    DeleteSession,
    NewSession,
    RenameSession,
    DuplicateSession,
    RestartPipewire,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct SessionInfo {
    pub current: String,
    pub path: String,
    pub sessions: Vec<String>,
}

impl SessionInfo {
    pub fn label(&self) -> String {
        if !self.current.is_empty() {
            return self.current.clone();
        }
        self.path
            .split('/')
            .rfind(|s| !s.is_empty())
            .unwrap_or("Session")
            .to_string()
    }

    pub fn can_create(&self, name: &str) -> bool {
        let name = name.trim();
        !name.is_empty() && !self.sessions.iter().any(|s| s == name)
    }

    pub fn free_copy_name(&self) -> String {
        let base = format!("{} copy", self.current);
        let numbered = (2..).map(|n| format!("{base} {n}"));
        std::iter::once(base.clone()).chain(numbered).find(|name| self.can_create(name)).unwrap_or(base)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct StoppedPlugin {
    pub stable_id: String,
    pub name: String,
    pub reason: String,
    pub outcome: String,
}

impl StoppedPlugin {
    pub fn bypassed(&self) -> bool {
        self.outcome == "bypassed"
    }

    pub fn title(&self) -> String {
        format!("{}{}", self.name, if self.bypassed() { " bypassed" } else { " stopped" })
    }

    pub fn explain(&self) -> String {
        let crashed = format!("It {} twice within 30 seconds, so ZestBay ", self.reason);
        if self.bypassed() {
            return crashed
                + "started it once more with its processing switched off. Audio now passes straight through it unchanged, and the plugin's own audio code is no longer run.\n\nRun again switches its processing back on; you can also do that later from Manage plugins.";
        }
        let stopped = crashed
            + "stopped restarting it. It ran in its own process, so the rest of your setup kept running.\n\n";
        let after = " Keep off remembers the choice across restarts; you can start it again from Manage plugins.";
        if self.outcome == "routed" {
            return stopped
                + "Whatever fed it is now connected straight to where its output went, without the effect, wherever your patchbay rules describe both connections. Anything else routed into it stays silent."
                + after;
        }
        stopped + "Audio routed into it stays silent until it runs again." + after
    }
}

pub fn accumulate_error(shown: Option<&str>, message: &str) -> String {
    let Some(existing) = shown else {
        return message.to_string();
    };
    if existing.contains(message) {
        return existing.to_string();
    }
    let combined = format!("{existing}\n\n{message}");
    let units: Vec<u16> = combined.encode_utf16().collect();
    if units.len() > ERROR_LIMIT {
        let tail = String::from_utf16_lossy(&units[units.len() - ERROR_LIMIT..]);
        format!("\u{2026}{tail}")
    } else {
        combined
    }
}

fn body_text<'a>(c: Colors, content: String) -> Element<'a, Msg> {
    text(content)
        .size(size::BODY)
        .font(SANS)
        .color(c.text_primary)
        .width(Length::Fill)
        .into()
}

pub fn error<'a>(c: Colors, message: &str, window_w: f32) -> Element<'a, Msg> {
    widgets::dialog(
        c,
        DialogSpec::new("Error", body_text(c, message.to_string()))
            .primary("OK", Some(Msg::ErrorClose))
            .width((window_w * 0.6).min(500.0)),
    )
}

pub fn stopped<'a>(c: Colors, plugin: &StoppedPlugin, window_w: f32) -> Element<'a, Msg> {
    let bypassed = plugin.bypassed();
    widgets::dialog(
        c,
        DialogSpec::new(plugin.title(), body_text(c, plugin.explain()))
            .primary(if bypassed { "Run again" } else { "Restart" }, Some(Msg::StoppedAccept))
            .secondary(if bypassed { "Leave bypassed" } else { "Keep off" }, Msg::StoppedReject)
            .width((window_w * 0.6).min(480.0)),
    )
}

pub fn shortcuts<'a>(c: Colors, window_h: f32) -> Element<'a, Msg> {
    widgets::dialog(
        c,
        DialogSpec::new("Keyboard and mouse shortcuts", super::shortcuts::body(c, window_h))
            .primary("Close", Some(Msg::ShortcutsClose))
            .width(super::shortcuts::WIDTH),
    )
}

fn session_name<'a>(
    c: Colors,
    title: &str,
    accept: &str,
    note: &'a str,
    name: &'a str,
    sessions: &SessionInfo,
) -> DialogSpec<'a, Msg> {
    let field = widgets::text_field(c, "Session name", name)
        .id(NEW_SESSION_ID)
        .width(Length::Fill)
        .on_input(Msg::NewSessionName)
        .on_submit(Msg::NewSessionSubmit);
    let body = column![
        watch(field).on_escape(Msg::DialogReject),
        text(note)
            .size(size::CAPTION)
            .font(SANS)
            .color(c.text_muted)
            .width(Length::Fill),
    ]
    .spacing(8)
    .width(Length::Fill);
    DialogSpec::new(title, body)
        .primary(accept, sessions.can_create(name).then_some(Msg::DialogAccept))
        .secondary("Cancel", Msg::DialogReject)
        .width(380.0)
}

pub fn view<'a>(
    c: Colors,
    which: Dialog,
    pending: &str,
    new_name: &'a str,
    sessions: &SessionInfo,
    window_w: f32,
) -> Element<'a, Msg> {
    let narrow = (window_w * 0.6).min(460.0);
    let spec = match which {
        Dialog::SwitchSession => DialogSpec::new(
            "Switch session?",
            body_text(
                c,
                format!(
                    "ZestBay saves this session, stops its plugins and loads \u{201c}{pending}\u{201d}. Audio through ZestBay's plugins stops for a few seconds."
                ),
            ),
        )
        .primary("Switch", Some(Msg::DialogAccept))
        .secondary("Cancel", Msg::DialogReject)
        .width(narrow),
        Dialog::DeleteSession => DialogSpec::new(
            "Delete session?",
            body_text(
                c,
                format!(
                    "The session \u{201c}{pending}\u{201d} and everything saved in it (plugins, links, rules, layout) is deleted. This can't be undone. Presets and settings are kept."
                ),
            ),
        )
        .primary("Delete", Some(Msg::DialogAccept))
        .secondary("Cancel", Msg::DialogReject)
        .width(narrow),
        Dialog::RestartPipewire => DialogSpec::new(
            "Restart PipeWire?",
            body_text(
                c,
                "This restarts PipeWire, PipeWire-Pulse and WirePlumber. All audio stops for a few seconds and some applications may need to reconnect or be restarted. ZestBay reconnects and restores its plugins and links by itself.".to_string(),
            ),
        )
        .primary("Restart", Some(Msg::DialogAccept))
        .secondary("Cancel", Msg::DialogReject)
        .width(narrow),
        Dialog::NewSession => session_name(
            c,
            "New session",
            "Create and switch",
            "The new session starts empty. ZestBay saves this one and switches to it.",
            new_name,
            sessions,
        ),
        Dialog::RenameSession => session_name(
            c,
            "Rename session",
            "Rename",
            "ZestBay saves this session, stops its plugins and loads it again under the new name. Audio through ZestBay's plugins stops for a few seconds.",
            new_name,
            sessions,
        ),
        Dialog::DuplicateSession => session_name(
            c,
            "Duplicate session",
            "Duplicate",
            "ZestBay saves this session and stores a copy under this name. This session stays open.",
            new_name,
            sessions,
        ),
    };
    widgets::dialog(c, spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plugin(outcome: &str) -> StoppedPlugin {
        StoppedPlugin {
            stable_id: "id".into(),
            name: "Reverb".into(),
            reason: "crashed".into(),
            outcome: outcome.into(),
        }
    }

    #[test]
    fn session_label_falls_back_to_the_folder() {
        let mut info = SessionInfo {
            current: String::new(),
            path: "/home/me/.config/zestbay/sessions/live/".into(),
            sessions: vec!["live".into()],
        };
        assert_eq!(info.label(), "live");
        info.path.clear();
        assert_eq!(info.label(), "Session");
        info.current = "Studio".into();
        assert_eq!(info.label(), "Studio");
    }

    #[test]
    fn new_session_names_must_be_new() {
        let info = SessionInfo {
            sessions: vec!["live".into()],
            ..SessionInfo::default()
        };
        assert!(!info.can_create("  "));
        assert!(!info.can_create(" live "));
        assert!(info.can_create("studio"));
    }

    #[test]
    fn a_copy_gets_a_name_that_is_free() {
        let mut info = SessionInfo {
            current: "live".into(),
            sessions: vec!["live".into()],
            ..SessionInfo::default()
        };
        assert_eq!(info.free_copy_name(), "live copy");
        info.sessions.push("live copy".into());
        assert_eq!(info.free_copy_name(), "live copy 2");
        info.sessions.push("live copy 2".into());
        assert_eq!(info.free_copy_name(), "live copy 3");
    }

    #[test]
    fn stopped_dialog_texts() {
        let p = plugin("bypassed");
        assert_eq!(p.title(), "Reverb bypassed");
        assert!(p.explain().starts_with("It crashed twice within 30 seconds, so ZestBay started it once more"));
        let p = plugin("routed");
        assert_eq!(p.title(), "Reverb stopped");
        assert!(p.explain().contains("Whatever fed it"));
        assert!(p.explain().ends_with("you can start it again from Manage plugins."));
        let p = plugin("stopped");
        assert!(p.explain().contains("Audio routed into it stays silent until it runs again. Keep off"));
    }

    #[test]
    fn errors_accumulate_and_trim() {
        assert_eq!(accumulate_error(None, "a"), "a");
        assert_eq!(accumulate_error(Some("a"), "b"), "a\n\nb");
        assert_eq!(accumulate_error(Some("a\n\nb"), "b"), "a\n\nb");
        let long = "x".repeat(3999);
        let out = accumulate_error(Some(&long), "yz");
        assert!(out.starts_with('\u{2026}'));
        assert_eq!(out.chars().count(), 4001);
        assert!(out.ends_with("\n\nyz"));
    }
}
