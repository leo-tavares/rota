mod environments;

use std::{collections::BTreeSet, ops::Range};

use eframe::egui::{self, ComboBox, Grid, Modal, ScrollArea, TextEdit, Ui};
use rota::{
    model::{Kind, Node, ProxyScheme, ProxySettings, State, unique_name},
    request::{self, Approval},
    sharing::{self, Package, Selection},
    workspace::{self, Error},
};

use crate::{editor::Bulk, theme};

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

pub struct VariableDraft {
    pub request: String,
    pub environment: Option<String>,
    pub destination: String,
    pub key: String,
    pub value: String,
    pub secret: bool,
    pub edit: bool,
    pub confirm: bool,
    pub feedback: String,
}

pub struct ExportDraft {
    selection: Selection,
    name: String,
    package: Package,
    text: String,
    preview_id: String,
    omitted: BTreeSet<String>,
    include: bool,
    edited: bool,
    reset: bool,
    feedback: String,
}

impl ExportDraft {
    pub fn new(state: &State, selection: Selection) -> Result<Self, Error> {
        let name = match &selection {
            Selection::Item(id) => state.path(id).last().map(|node| node.name.clone()),
            Selection::Environment(id) => state.environment(id).map(|env| env.name.clone()),
        }
        .unwrap_or_else(|| "Rota".into());
        let (package, omitted) = sharing::export(state, &selection, false)?;
        Ok(Self {
            selection,
            name,
            text: package.preview()?,
            preview_id: rota::model::id(),
            package,
            omitted,
            include: false,
            edited: false,
            reset: false,
            feedback: String::new(),
        })
    }

    fn change_mode(&mut self, state: &State) -> Result<(), Error> {
        let include = !self.include;
        let (package, omitted) = sharing::export(state, &self.selection, include)?;
        self.text = package.preview()?;
        self.preview_id = rota::model::id();
        self.package = package;
        self.omitted = omitted;
        self.include = include;
        self.edited = false;
        self.reset = false;
        self.feedback.clear();
        Ok(())
    }

    fn mask(&mut self, range: Option<Range<usize>>) -> Result<(), Error> {
        let range = range.ok_or_else(|| Error::Invalid("Select a value in the preview.".into()))?;
        self.package.mask(range, self.include, &mut self.omitted)?;
        self.text = self.package.preview()?;
        self.preview_id = rota::model::id();
        self.edited = true;
        self.feedback = "Selection redacted in the export.".into();
        Ok(())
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

fn name_dialog(
    ui: &mut Ui,
    state: &mut State,
    action: &NameAction,
    name: &mut String,
    feedback: &mut String,
    focus: &mut bool,
    output: &mut ResultState,
) {
    let response = ui.add(
        TextEdit::singleline(name)
            .hint_text(theme::subdued("Name"))
            .desired_width(f32::INFINITY),
    );
    if *focus {
        response.request_focus();
        *focus = false;
    }
    let enter = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    show_feedback(ui, feedback);
    let label = if matches!(action, NameAction::New { .. }) {
        "Create"
    } else {
        "Save"
    };
    if confirm_controls(ui, label, output) || enter {
        let name = name.trim();
        if name.is_empty() {
            *feedback = "Enter a name.".into();
            return;
        }
        let result = match action {
            NameAction::New { kind, parent } => {
                let mut parent = parent.clone();
                if *kind != Kind::Collection && parent.is_none() {
                    parent = state.roots.first().map(|root| root.id.clone());
                    if parent.is_none() {
                        parent = state
                            .insert(Node::new(Kind::Collection, "My collection"), None)
                            .ok();
                    }
                }
                state.insert(Node::new(*kind, name), parent.as_deref())
            }
            NameAction::Rename(id) => {
                let path = state.path(id);
                let parent = path.iter().rev().nth(1).map(|node| node.id.clone());
                let siblings = state.siblings_mut(parent.as_deref());
                if let Some(siblings) = siblings {
                    let name = unique_name(
                        name,
                        siblings
                            .iter()
                            .filter(|node| node.id != *id)
                            .map(|node| node.name.as_str()),
                    );
                    if let Some(node) = siblings.iter_mut().find(|node| node.id == *id) {
                        node.name = name;
                    }
                    Ok(id.clone())
                } else {
                    Err("Item not found.".into())
                }
            }
        };
        match result {
            Ok(id) => {
                output.changed = true;
                output.close(Some(Action::Select(id)));
            }
            Err(error) => *feedback = error,
        }
    }
}

fn move_dialog(
    ui: &mut Ui,
    state: &mut State,
    id: &str,
    destination: &mut String,
    feedback: &mut String,
    output: &mut ResultState,
) {
    fn parents(items: &[Node], source: &str, base: &str, choices: &mut Vec<(String, String)>) {
        for item in items {
            if item.id == source || item.kind() == Kind::Request {
                continue;
            }
            let name = if base.is_empty() {
                item.name.clone()
            } else {
                format!("{base} / {}", item.name)
            };
            choices.push((item.id.clone(), name.clone()));
            parents(item.children(), source, &name, choices);
        }
    }
    let mut choices = Vec::new();
    parents(&state.roots, id, "", &mut choices);
    ui.label(theme::subdued("Select a destination"));
    ScrollArea::vertical().max_height(235.0).show(ui, |ui| {
        for (parent, path) in choices {
            ui.selectable_value(destination, parent, path);
        }
    });
    show_feedback(ui, feedback);
    if confirm_controls(ui, "Move", output) {
        match state.move_node(id, destination) {
            Ok(()) => {
                output.changed = true;
                output.close(Some(Action::Select(id.into())));
            }
            Err(error) => *feedback = error,
        }
    }
}

fn delete_dialog(ui: &mut Ui, state: &mut State, id: &str, name: &str, output: &mut ResultState) {
    ui.label(format!("Delete “{name}” and any items it contains?"));
    if confirm_controls(ui, "Delete", output)
        && let Some(mut removed) = state.remove(id)
    {
        let mut ids = Vec::new();
        removed.visit_mut(&mut |node| ids.push(node.id.clone()));
        if ids.contains(&state.selected) {
            state.selected.clear();
        }
        output.changed = true;
        output.close(Some(Action::Removed(ids)));
    }
}

fn approval_dialog(ui: &mut Ui, id: &str, approval: &Approval, output: &mut ResultState) {
    ui.label(format!(
        "This request uses credentials from “{}”.",
        approval.source
    ));
    ui.monospace(&approval.origin);
    ui.label(theme::subdued(
        "Allow these credentials to be used for this origin.",
    ));
    ui.horizontal(|ui| {
        if theme::primary(ui, "Authorize and send", true, 0.0).clicked() {
            output.close(Some(Action::Send {
                id: id.into(),
                approval: Some(approval.clone()),
                with_auth: true,
            }));
        }
        if ui.button("Send without Auth").clicked() {
            output.close(Some(Action::Send {
                id: id.into(),
                approval: None,
                with_auth: false,
            }));
        }
        if ui.button("Cancel").clicked() {
            output.close(None);
        }
    });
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

fn proxy_dialog(
    ui: &mut Ui,
    state: &mut State,
    settings: &mut ProxySettings,
    feedback: &mut String,
    output: &mut ResultState,
) {
    let mut changed = ui.checkbox(&mut settings.enabled, "Use a proxy").changed();
    ui.add_enabled_ui(settings.enabled, |ui| {
        Grid::new("proxy_fields").num_columns(2).show(ui, |ui| {
            ui.label("Scheme");
            ComboBox::from_id_salt("proxy_scheme")
                .selected_text(settings.scheme.label())
                .show_ui(ui, |ui| {
                    changed |= ui
                        .selectable_value(&mut settings.scheme, ProxyScheme::Http, "HTTP")
                        .changed();
                    changed |= ui
                        .selectable_value(&mut settings.scheme, ProxyScheme::Https, "HTTPS")
                        .changed();
                });
            ui.end_row();
            ui.label("Host");
            changed |= ui.text_edit_singleline(&mut settings.host).changed();
            ui.end_row();
            ui.label("Port");
            changed |= ui.text_edit_singleline(&mut settings.port).changed();
            ui.end_row();
            ui.label("Bypass");
            ui.add(
                TextEdit::singleline(&mut settings.bypass)
                    .hint_text(theme::subdued("localhost, *.example.com")),
            );
            ui.end_row();
        });
        ui.separator();
        changed |= ui
            .checkbox(&mut settings.authenticate, "Use Basic Auth for the proxy")
            .changed();
        ui.add_enabled_ui(settings.authenticate, |ui| {
            Grid::new("proxy_auth").num_columns(2).show(ui, |ui| {
                ui.label("Username");
                changed |= ui.text_edit_singleline(&mut settings.username).changed();
                ui.end_row();
                ui.label("Password");
                changed |= ui
                    .add(TextEdit::singleline(&mut settings.password).password(true))
                    .changed();
                ui.end_row();
            });
        });
    });
    if changed {
        settings.allow_plain_auth = false;
        feedback.clear();
    }
    if settings.enabled && settings.authenticate && settings.scheme == ProxyScheme::Http {
        ui.colored_label(
            theme::WARNING,
            "HTTP sends proxy credentials over an unencrypted connection.",
        );
        ui.checkbox(
            &mut settings.allow_plain_auth,
            "Allow unencrypted proxy credentials",
        );
    }
    show_feedback(ui, feedback);
    if confirm_controls(ui, "Save", output) {
        match request::configured_proxy(settings)
            .and_then(|proxy| proxy.as_ref().map_or(Ok(()), |proxy| proxy.check_auth()))
        {
            Ok(_) => {
                let mut updated = settings.clone();
                if updated.scheme == ProxyScheme::Https || !updated.authenticate || !updated.enabled
                {
                    updated.allow_plain_auth = false;
                }
                state.proxy = Some(updated);
                output.changed = true;
                output.close(None);
            }
            Err(error) => *feedback = error.to_string(),
        }
    }
}

fn export_dialog(ui: &mut Ui, state: &State, draft: &mut ExportDraft, output: &mut ResultState) {
    ui.label(&draft.name);
    let mut include = draft.include;
    if ui
        .checkbox(
            &mut include,
            "Include passwords, tokens, and secret variables",
        )
        .changed()
    {
        if draft.edited {
            draft.reset = true;
        } else if let Err(error) = draft.change_mode(state) {
            draft.feedback = error.to_string();
        }
    }
    if draft.reset {
        ui.horizontal(|ui| {
            ui.label("Changing this setting clears your manual redactions.");
            if ui.button("Reset preview").clicked()
                && let Err(error) = draft.change_mode(state)
            {
                draft.feedback = error.to_string();
            }
            if ui.button("Keep edits").clicked() {
                draft.reset = false;
            }
        });
    }
    if draft.include {
        ui.colored_label(
            theme::WARNING,
            "The exported file will include the secrets shown below.",
        );
    } else if !draft.omitted.is_empty() {
        ui.label(theme::subdued(format!(
            "Automatically redacted {} sensitive field(s).",
            draft.omitted.len()
        )))
        .on_hover_text(draft.omitted.iter().cloned().collect::<Vec<_>>().join("\n"));
    }
    ui.label(theme::subdued(
        "Select a value in the preview to redact it.",
    ));
    let selected = ScrollArea::both()
        .max_height(330.0)
        .show(ui, |ui| {
            let mut text = draft.text.as_str();
            let edit = TextEdit::multiline(&mut text)
                .code_editor()
                .id_salt(&draft.preview_id)
                .desired_width(595.0)
                .desired_rows(13)
                .show(ui);
            edit.state
                .cursor
                .range(&edit.galley)
                .map(|range| range.as_sorted_char_range())
                .filter(|range| !range.is_empty())
        })
        .inner;
    show_feedback(ui, &draft.feedback);
    if ui.button("Redact selection").clicked()
        && let Err(error) = draft.mask(selected)
    {
        draft.feedback = error.to_string();
    }
    if confirm_controls(ui, "Save export…", output) {
        let name: String = draft
            .name
            .chars()
            .take(100)
            .map(|ch| {
                if ch.is_control() || "<>:\"/\\|?*".contains(ch) {
                    '_'
                } else {
                    ch
                }
            })
            .collect();
        let name = name.trim_matches([' ', '.']);
        let name = if name.is_empty() { "rota" } else { name };
        if let Some(file) = rfd::FileDialog::new()
            .set_title("Save export")
            .set_file_name(format!("{name}.rota.json"))
            .add_filter("JSON files", &["json"])
            .save_file()
        {
            match workspace::write_atomic(&file, draft.text.as_bytes()) {
                Ok(()) => output.close(Some(Action::Notify("Export saved.".into(), false))),
                Err(error) => draft.feedback = error.to_string(),
            }
        }
    }
}

fn variable_dialog(ui: &mut Ui, draft: &mut VariableDraft, output: &mut ResultState) {
    ui.label(format!("Environment · {}", draft.destination));
    if draft.environment.is_none() {
        ui.label(theme::subdued(
            "Rota will create this environment and link it to the request.",
        ));
    }
    Grid::new("response_variable")
        .num_columns(2)
        .show(ui, |ui| {
            ui.label("Name");
            ui.add_enabled(!draft.edit, TextEdit::singleline(&mut draft.key));
            ui.end_row();
            ui.label("Value");
            ui.add(TextEdit::singleline(&mut draft.value).password(draft.secret));
            ui.end_row();
        });
    ui.checkbox(&mut draft.secret, "Secret variable");
    show_feedback(ui, &draft.feedback);
    if confirm_controls(
        ui,
        if draft.confirm {
            "Replace value"
        } else {
            "Save"
        },
        output,
    ) {
        output.close(Some(Action::Variable(VariableDraft {
            request: draft.request.clone(),
            environment: draft.environment.clone(),
            destination: draft.destination.clone(),
            key: draft.key.clone(),
            value: draft.value.clone(),
            secret: draft.secret,
            edit: draft.edit,
            confirm: draft.confirm,
            feedback: String::new(),
        })));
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
