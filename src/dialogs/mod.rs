mod collections;
mod environments;
mod export;
mod network;
mod variable;

use eframe::egui::{self, Modal, TextEdit, Ui};
use rota::{
    model::{Kind, Node, ProxySettings, State},
    request::{self, Approval},
};

use crate::{editor::Bulk, theme};

use collections::{delete_dialog, move_dialog, name_dialog};
pub use export::ExportDraft;
use export::export_dialog;
use network::{approval_dialog, proxy_dialog};
pub use variable::VariableDraft;
use variable::variable_dialog;

pub enum NameAction {
    New { kind: Kind, parent: Option<String> },
    Rename(String),
}

pub enum Dialog {
    Name {
        action: NameAction,
        name: String,
        feedback: String,
        focus: bool,
    },
    Move {
        id: String,
        destination: String,
        feedback: String,
    },
    Delete {
        id: String,
        name: String,
    },
    Approval {
        id: String,
        approval: Approval,
    },
    Bulk {
        id: String,
        kind: Bulk,
        text: String,
        feedback: String,
    },
    Proxy {
        settings: Box<ProxySettings>,
        feedback: String,
    },
    Environments(environments::Manager),
    Export(Box<ExportDraft>),
    Variable(VariableDraft),
}

impl Dialog {
    pub fn environments(id: String) -> Self {
        Self::Environments(environments::Manager::new(id))
    }

    fn title(&self) -> &'static str {
        match self {
            Self::Name {
                action:
                    NameAction::New {
                        kind: Kind::Collection,
                        ..
                    },
                ..
            } => "New collection",
            Self::Name {
                action:
                    NameAction::New {
                        kind: Kind::Folder, ..
                    },
                ..
            } => "New folder",
            Self::Name {
                action: NameAction::New { .. },
                ..
            } => "New request",
            Self::Name { .. } => "Rename item",
            Self::Move { .. } => "Move item",
            Self::Delete { .. } => "Delete item",
            Self::Approval { .. } => "Authorize this origin?",
            Self::Bulk { .. } => "Bulk paste",
            Self::Proxy { .. } => "Proxy settings",
            Self::Environments(_) => "Environments",
            Self::Export(_) => "Review export",
            Self::Variable(draft) if draft.edit => "Edit variable",
            Self::Variable(_) => "Save to environment",
        }
    }
}

pub enum Action {
    Send {
        id: String,
        approval: Option<Approval>,
        with_auth: bool,
    },
    Variable(VariableDraft),
    Select(String),
    Removed(Vec<String>),
    ExportEnvironment(String),
    Notify(String, bool),
}

pub struct ResultState {
    pub keep: bool,
    pub changed: bool,
    pub action: Option<Action>,
}

impl ResultState {
    fn close(&mut self, action: Option<Action>) {
        self.keep = false;
        self.action = action;
    }
}

pub fn show(context: &egui::Context, dialog: &mut Dialog, state: &mut State) -> ResultState {
    let title = dialog.title();
    let response = Modal::new(egui::Id::new(("rota_dialog", title)))
        .frame(
            egui::Frame::popup(&context.style())
                .inner_margin(egui::Margin::same(theme::INSET))
                .corner_radius(8),
        )
        .show(context, |ui| {
            ui.set_width(
                if matches!(dialog, Dialog::Export(_) | Dialog::Environments(_)) {
                    620.0
                } else {
                    455.0
                },
            );
            ui.heading(title);
            ui.separator();
            let mut output = ResultState {
                keep: true,
                changed: false,
                action: None,
            };
            match dialog {
                Dialog::Name {
                    action,
                    name,
                    feedback,
                    focus,
                } => name_dialog(ui, state, action, name, feedback, focus, &mut output),
                Dialog::Move {
                    id,
                    destination,
                    feedback,
                } => move_dialog(ui, state, id, destination, feedback, &mut output),
                Dialog::Delete { id, name } => delete_dialog(ui, state, id, name, &mut output),
                Dialog::Approval { id, approval } => approval_dialog(ui, id, approval, &mut output),
                Dialog::Bulk {
                    id,
                    kind,
                    text,
                    feedback,
                } => bulk_dialog(ui, state, id, *kind, text, feedback, &mut output),
                Dialog::Proxy { settings, feedback } => {
                    proxy_dialog(ui, state, settings, feedback, &mut output)
                }
                Dialog::Environments(manager) => {
                    environments::show(ui, state, manager, &mut output)
                }
                Dialog::Export(draft) => export_dialog(ui, state, draft, &mut output),
                Dialog::Variable(draft) => variable_dialog(ui, draft, &mut output),
            }
            output
        });
    let close = response.should_close();
    let mut result = response.inner;
    if close {
        result.keep = false;
    }
    result
}

fn bulk_dialog(
    ui: &mut Ui,
    state: &mut State,
    id: &str,
    kind: Bulk,
    text: &mut String,
    feedback: &mut String,
    output: &mut ResultState,
) {
    ui.label(match kind {
        Bulk::Headers => "Paste one Name: value pair per line.",
        _ => "Paste URL-encoded pairs such as limit=20&skip=40.",
    });
    ui.add(
        TextEdit::multiline(text)
            .code_editor()
            .desired_rows(8)
            .desired_width(f32::INFINITY),
    );
    show_feedback(ui, feedback);
    if confirm_controls(ui, "Add rows", output) {
        let rows = match kind {
            Bulk::Headers => request::paste_headers(text),
            _ => Ok(request::paste_pairs(text)),
        };
        match rows {
            Ok(rows) => {
                if let Some(request) = state.node_mut(id).and_then(Node::request_mut) {
                    let target = match kind {
                        Bulk::Headers => &mut request.headers,
                        Bulk::Params => &mut request.params,
                        Bulk::Form => &mut request.form,
                    };
                    output.changed = !rows.is_empty();
                    target.extend(rows);
                }
                output.close(None);
            }
            Err(error) => *feedback = error.to_string(),
        }
    }
}

pub(super) fn show_feedback(ui: &mut Ui, feedback: &str) {
    if !feedback.is_empty() {
        ui.colored_label(theme::WARNING, feedback);
    }
}

pub(super) fn confirm_controls(ui: &mut Ui, action: &str, output: &mut ResultState) -> bool {
    ui.add_space(theme::GAP);
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let clicked = theme::primary(ui, action, true, 76.0).clicked();
        if ui.button("Cancel").clicked() {
            output.close(None);
        }
        clicked
    })
    .inner
}
