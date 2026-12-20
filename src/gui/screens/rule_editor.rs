mod model;
mod view;

use iced::keyboard::{key, Key, Modifiers};
use iced::widget::operation;
use iced::{window, Size, Subscription, Task};
use crate::gui::Element;

use crate::gui::backend::shown::parse;
use crate::gui::screen::{window_settings, Action, Cx, Vcx, Window};
use crate::ui::controller::UiSignal;

use model::{Backup, NodeName, Rule};

const SOURCE_FIELD: &str = "rule-editor-source-pattern";
const TARGET_FIELD: &str = "rule-editor-target-pattern";
const BACKUP_NAME_FIELD: &str = "rule-editor-backup-name";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dialog {
    Snapshot,
    Restore,
    BackupName,
    AddRule,
    Backups,
}

#[derive(Debug, Clone)]
pub enum Msg {
    Filter(String),
    TogglePatchbay(bool),
    ToggleRule(String),
    RemoveRule(String),
    ApplyRules,
    Open(Dialog),
    Accept(Dialog),
    Reject(Dialog),
    Backdrop,
    RestoreBackup(String),
    DeleteBackup(String),
    BackupName(String),
    AddAction(usize),
    AddSource(String),
    AddTarget(String),
    AddSourceType(usize),
    AddTargetType(usize),
    SourceSubmitted,
    TargetSubmitted,
    QuickFill(usize),
}

#[derive(Default)]
struct AddRule {
    action: usize,
    source: String,
    target: String,
    source_type: usize,
    target_type: usize,
}

impl AddRule {
    fn accept_enabled(&self) -> bool {
        !self.source.is_empty() && !self.target.is_empty()
    }

    fn reset(&mut self) {
        *self = AddRule::default();
    }
}

#[derive(Default)]
pub struct State {
    visible: bool,
    rules: Vec<Rule>,
    node_names: Vec<NodeName>,
    backups: Vec<Backup>,
    pending_restore: String,
    filter: String,
    dialogs: Vec<Dialog>,
    add: AddRule,
    backup_name: String,
}

impl State {
    pub fn settings() -> window::Settings {
        window_settings(Size::new(760.0, 780.0), Size::new(560.0, 420.0))
    }

    pub fn title(&self) -> String {
        String::from("Patchbay Rules")
    }

    pub fn on_open(&mut self, cx: &mut Cx) -> Task<Msg> {
        self.visible = true;
        self.load_rules(cx);
        self.load_backups(cx);
        Task::none()
    }

    pub fn confirm_snapshot(&mut self, cx: &mut Cx) {
        self.visible = true;
        self.load_rules(cx);
        self.load_backups(cx);
        self.push(Dialog::Snapshot);
        cx.act(Action::Open(Window::Rules));
    }

    pub fn on_close(&mut self, _cx: &mut Cx) {
        self.visible = false;
    }

    pub fn update(&mut self, msg: Msg, cx: &mut Cx) -> Task<Msg> {
        match msg {
            Msg::Filter(text) => self.filter = text,
            Msg::TogglePatchbay(on) => {
                cx.ctl().toggle_patchbay(on);
            }
            Msg::ToggleRule(id) => {
                if !id.is_empty() {
                    cx.ctl().toggle_rule(id);
                    self.rules_edited(cx);
                }
            }
            Msg::RemoveRule(id) => {
                if !id.is_empty() {
                    cx.ctl().remove_rule(id);
                    self.rules_edited(cx);
                }
            }
            Msg::ApplyRules => cx.ctl().apply_rules(),
            Msg::Open(dialog) => return self.show(dialog, cx),
            Msg::Accept(dialog) => self.accept(dialog, cx),
            Msg::Reject(dialog) => self.reject(dialog),
            Msg::Backdrop => {
                if let Some(top) = self.dialogs.last().copied() {
                    self.reject(top);
                }
            }
            Msg::RestoreBackup(filename) => {
                self.pending_restore = filename;
                return self.show(Dialog::Restore, cx);
            }
            Msg::DeleteBackup(filename) => {
                if !filename.is_empty() {
                    cx.ctl().delete_rule_backup(filename);
                    self.load_backups(cx);
                }
            }
            Msg::BackupName(text) => self.backup_name = text,
            Msg::AddAction(i) => self.add.action = i,
            Msg::AddSource(text) => self.add.source = text,
            Msg::AddTarget(text) => self.add.target = text,
            Msg::AddSourceType(i) => self.add.source_type = i,
            Msg::AddTargetType(i) => self.add.target_type = i,
            Msg::SourceSubmitted => return operation::focus(TARGET_FIELD),
            Msg::TargetSubmitted => {
                if self.add.accept_enabled() {
                    self.accept(Dialog::AddRule, cx);
                }
            }
            Msg::QuickFill(index) => {
                if let Some(node) = self.node_names.get(index) {
                    let idx = node.type_index();
                    if self.add.source.is_empty() {
                        self.add.source = node.name.clone();
                        if let Some(i) = idx {
                            self.add.source_type = i;
                        }
                    } else {
                        self.add.target = node.name.clone();
                        if let Some(i) = idx {
                            self.add.target_type = i;
                        }
                    }
                }
            }
        }
        Task::none()
    }

    pub fn signal(&mut self, signal: &UiSignal, cx: &mut Cx) {
        if matches!(signal, UiSignal::GraphChanged | UiSignal::RulesChanged) && self.visible {
            self.load_rules(cx);
        }
    }

    pub fn key(&mut self, key: &Key, _modifiers: Modifiers, cx: &mut Cx) -> Task<Msg> {
        if *key == Key::Named(key::Named::Escape) {
            match self.dialogs.last().copied() {
                Some(top) => self.reject(top),
                None => cx.act(Action::Close(Window::Rules)),
            }
        }
        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Msg> {
        Subscription::none()
    }

    pub fn view<'a>(&'a self, vcx: &Vcx<'a>) -> Element<'a, Msg> {
        view::view(self, vcx)
    }

    fn load_rules(&mut self, cx: &mut Cx) {
        cx.ask(
            |mut ctl| (parse(&ctl.as_mut().get_rules_json()), parse(&ctl.get_node_names_json())),
            |state: &mut Self, (rules, node_names), _| {
                state.rules = rules;
                state.node_names = node_names;
            },
        );
    }

    fn load_backups(&mut self, cx: &mut Cx) {
        cx.ask(|ctl| parse(&ctl.list_rule_backups_json()), |state: &mut Self, backups, _| state.backups = backups);
    }

    fn rules_edited(&mut self, cx: &mut Cx) {
        self.load_rules(cx);
        cx.ctl().rules_edited();
    }

    fn push(&mut self, dialog: Dialog) {
        self.dialogs.retain(|d| *d != dialog);
        self.dialogs.push(dialog);
    }

    fn show(&mut self, dialog: Dialog, cx: &mut Cx) -> Task<Msg> {
        self.push(dialog);
        match dialog {
            Dialog::Backups => {
                self.load_backups(cx);
                Task::none()
            }
            Dialog::BackupName => {
                self.backup_name.clear();
                operation::focus(BACKUP_NAME_FIELD)
            }
            Dialog::AddRule => operation::focus(SOURCE_FIELD),
            Dialog::Snapshot | Dialog::Restore => Task::none(),
        }
    }

    fn dismiss(&mut self, dialog: Dialog) {
        self.dialogs.retain(|d| *d != dialog);
    }

    fn reject(&mut self, dialog: Dialog) {
        self.dismiss(dialog);
        if dialog == Dialog::Restore {
            self.pending_restore.clear();
        }
    }

    fn accept(&mut self, dialog: Dialog, cx: &mut Cx) {
        self.dismiss(dialog);
        match dialog {
            Dialog::Snapshot => {
                cx.ctl().snapshot_rules();
                self.rules_edited(cx);
            }
            Dialog::Restore => {
                if !self.pending_restore.is_empty() {
                    let filename = std::mem::take(&mut self.pending_restore);
                    cx.ctl().restore_rule_backup(filename);
                    self.rules_edited(cx);
                    self.load_backups(cx);
                }
            }
            Dialog::BackupName => {
                let name = std::mem::take(&mut self.backup_name);
                cx.ctl().backup_rules(name);
                self.load_backups(cx);
            }
            Dialog::AddRule => {
                if !self.add.accept_enabled() {
                    return;
                }
                cx.ctl().add_rule(
                    self.add.source.clone(),
                    model::type_argument(self.add.source_type),
                    self.add.target.clone(),
                    model::type_argument(self.add.target_type),
                    String::from(if self.add.action == 1 { "block" } else { "connect" }),
                );
                self.add.reset();
                self.rules_edited(cx);
            }
            Dialog::Backups => {}
        }
    }
}
