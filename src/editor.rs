use eframe::egui::{
    self, ComboBox, Grid, RichText, ScrollArea, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};
use rota::{
    model::{Auth, AuthMode, BodyKind, INHERIT, NONE, Pair, State},
    request::METHODS,
};

use crate::theme;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Params,
    Headers,
    Body,
    Auth,
    Environment,
}

#[derive(Clone, Copy)]
pub enum Bulk {
    Params,
    Headers,
    Form,
}

impl Bulk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Params => "Params",
            Self::Headers => "Headers",
            Self::Form => "Form URL Encoded",
        }
    }
}

pub enum Command {
    Send,
    Cancel,
    EditVariable(String),
    Bulk(Bulk),
    ManageEnvironment(String),
}

pub struct Result {
    pub changed: bool,
    pub command: Option<Command>,
}

#[derive(Default)]
pub struct Editor {
    pub tab: Tab,
    pub missing: Option<String>,
    pub json_cursor: Option<usize>,
}

pub fn show(
    ui: &mut Ui,
    state: &mut State,
    selected: &str,
    editor: &mut Editor,
    busy: bool,
) -> Result {
    let mut result = Result {
        changed: false,
        command: None,
    };
    let path = state.path(selected);
    let Some(item) = path.last() else {
        ui.heading("Collections");
        ui.label(theme::subdued(
            "Select a request or create a collection to get started.",
        ));
        return result;
    };
    let parents = path[..path.len() - 1]
        .iter()
        .map(|item| item.name.as_str())
        .collect::<Vec<_>>()
        .join("  /  ");
    let effective_auth = State::auth_source(&path).map_or("No Auth".into(), |node| {
        format!("{} from {}", node.auth.mode.label(), node.name)
    });
    let environment_id = state.active_env(&path).to_owned();
    let environment_name = state
        .environment(&environment_id)
        .map_or("No environment".into(), |env| env.name.clone());
    let environments = environment_choices(state, true);
    let title = item.name.clone();
    let kind = item.kind();
    let node = state.node_mut(selected).unwrap();
    ui.heading(title);
    if !parents.is_empty() {
        ui.label(theme::subdued(parents));
    }
    let is_request = node.request().is_some();
    if let Some(request) = node.request_mut() {
        ui.horizontal(|ui| {
            let custom = !METHODS.contains(&request.method.as_str());
            let mut focus_custom = false;
            ComboBox::from_id_salt("set_method")
                .selected_text(if custom { "Custom" } else { &request.method })
                .width(82.0)
                .show_ui(ui, |ui| {
                    for &method in METHODS {
                        result.changed |= ui
                            .selectable_value(&mut request.method, method.into(), method)
                            .changed();
                    }
                    if ui.selectable_label(custom, "Custom method…").clicked() {
                        if !custom {
                            request.method.clear();
                            result.changed = true;
                        }
                        focus_custom = true;
                        ui.close_menu();
                    }
                });
            if !METHODS.contains(&request.method.as_str()) {
                let input = ui.add(
                    TextEdit::singleline(&mut request.method)
                        .desired_width(95.0)
                        .hint_text("Method name"),
                );
                if focus_custom {
                    input.request_focus();
                }
                result.changed |= input.changed();
            }
            let button = if busy { "Cancel" } else { "Send" };
            let width = (ui.available_width() - 86.0).max(95.0);
            result.changed |= ui
                .add_sized(
                    [width, 30.0],
                    TextEdit::singleline(&mut request.url)
                        .font(egui::TextStyle::Monospace)
                        .hint_text("https://api.example.com"),
                )
                .changed();
            if ui
                .add_sized([70.0, 30.0], theme::primary(button))
                .on_hover_text("Ctrl+Enter to send")
                .clicked()
            {
                result.command = Some(if busy { Command::Cancel } else { Command::Send });
            }
        });
        if request.method == "CONNECT" {
            ui.horizontal(|ui| {
                ui.label("CONNECT target");
                result.changed |= ui
                    .text_edit_singleline(&mut request.target)
                    .on_hover_text("Optional host:port")
                    .changed();
            });
        }
        if let Some(key) = &editor.missing {
            ui.horizontal(|ui| {
                ui.colored_label(theme::WARNING, format!("Missing variable · {key}"));
                if ui.button("Edit variable").clicked() {
                    result.command = Some(Command::EditVariable(key.clone()));
                }
            });
        }
    } else {
        ui.label(theme::subdued(format!("{} settings", kind.label())));
    }

    ui.horizontal(|ui| {
        for (tab, name) in [
            (Tab::Params, "Params"),
            (Tab::Headers, "Headers"),
            (Tab::Body, "Body"),
            (Tab::Auth, "Auth"),
            (Tab::Environment, "Environment"),
        ] {
            if is_request || matches!(tab, Tab::Auth | Tab::Environment) {
                ui.selectable_value(&mut editor.tab, tab, name);
            }
        }
    });
    if !is_request && !matches!(editor.tab, Tab::Auth | Tab::Environment) {
        editor.tab = Tab::Auth;
    }
    ui.separator();
    ScrollArea::vertical()
        .id_salt(("request_fields", selected))
        .auto_shrink([false, false])
        .show(ui, |ui| match editor.tab {
            Tab::Auth => result.changed |= auth(ui, &mut node.auth, &effective_auth),
            Tab::Environment => {
                ui.label("Environment");
                result.changed |=
                    pick_environment(ui, "node_environment", &mut node.env, &environments);
                ui.label(theme::subdued(format!(
                    "Resolved environment · {environment_name}"
                )));
                if ui.button("Manage environments…").clicked() {
                    result.command = Some(Command::ManageEnvironment(environment_id));
                }
            }
            tab => {
                let Some(request) = node.request_mut() else {
                    return;
                };
                match tab {
                    Tab::Params => pairs(ui, &mut request.params, Bulk::Params, &mut result),
                    Tab::Headers => pairs(ui, &mut request.headers, Bulk::Headers, &mut result),
                    Tab::Body => {
                        ComboBox::from_id_salt("body_kind")
                            .selected_text(request.body_kind.label())
                            .show_ui(ui, |ui| {
                                for kind in BodyKind::ALL {
                                    result.changed |= ui
                                        .selectable_value(
                                            &mut request.body_kind,
                                            kind,
                                            kind.label(),
                                        )
                                        .changed();
                                }
                            });
                        match request.body_kind {
                            BodyKind::None => {
                                ui.label(theme::subdued("This request has no body."));
                            }
                            BodyKind::Form => pairs(ui, &mut request.form, Bulk::Form, &mut result),
                            BodyKind::File => {
                                ui.horizontal(|ui| {
                                    if ui.button("Choose file…").clicked()
                                        && let Some(path) = rfd::FileDialog::new().pick_file()
                                    {
                                        request.file = path.to_string_lossy().into_owned();
                                        result.changed = true;
                                    }
                                    result.changed |= ui
                                        .add(
                                            TextEdit::singleline(&mut request.file)
                                                .desired_width(f32::INFINITY)
                                                .hint_text("File path"),
                                        )
                                        .changed();
                                });
                            }
                            BodyKind::Json | BodyKind::Text => {
                                let mut output = TextEdit::multiline(&mut request.body)
                                    .code_editor()
                                    .desired_width(f32::INFINITY)
                                    .desired_rows(6)
                                    .hint_text("Request body")
                                    .show(ui);
                                result.changed |= output.response.changed();
                                if let Some(position) = editor.json_cursor.take() {
                                    let position = request.body[..position.min(request.body.len())]
                                        .chars()
                                        .count();
                                    output.state.cursor.set_char_range(Some(CCursorRange::one(
                                        CCursor::new(position),
                                    )));
                                    output.state.store(ui.ctx(), output.response.id);
                                    output.response.request_focus();
                                    output.response.scroll_to_me(None);
                                }
                            }
                        }
                    }
                    _ => {}
                }
            }
        });
    result
}

pub fn environment_combo(
    ui: &mut Ui,
    salt: &str,
    value: &mut String,
    state: &State,
    inherit: bool,
) -> bool {
    pick_environment(ui, salt, value, &environment_choices(state, inherit))
}

fn environment_choices(state: &State, inherit: bool) -> Vec<(String, String)> {
    let mut options = Vec::new();
    if inherit {
        options.push((INHERIT.into(), "Inherit from parent".into()));
    }
    options.push((NONE.into(), "No environment".into()));
    options.extend(
        state
            .environments
            .iter()
            .map(|env| (env.id.clone(), env.name.clone())),
    );
    options
}

fn pick_environment(
    ui: &mut Ui,
    salt: &str,
    value: &mut String,
    options: &[(String, String)],
) -> bool {
    let mut changed = false;
    let label = options
        .iter()
        .find(|(id, _)| id == value)
        .map_or("No environment", |(_, name)| name);
    ComboBox::from_id_salt(salt)
        .selected_text(label)
        .width(166.0)
        .show_ui(ui, |ui| {
            for (id, name) in options {
                changed |= ui.selectable_value(value, id.clone(), name).changed();
            }
        });
    changed
}

fn auth(ui: &mut Ui, auth: &mut Auth, effective: &str) -> bool {
    let mut changed = false;
    ComboBox::from_id_salt("auth_type")
        .selected_text(auth.mode.label())
        .show_ui(ui, |ui| {
            for mode in AuthMode::ALL {
                changed |= ui
                    .selectable_value(&mut auth.mode, mode, mode.label())
                    .changed();
            }
        });
    match auth.mode {
        AuthMode::Inherit => {
            ui.label(theme::subdued(effective));
        }
        AuthMode::None => {
            ui.label(theme::subdued("No credentials are configured in Auth."));
        }
        AuthMode::Bearer => {
            ui.label("Token");
            changed |= ui
                .add(
                    TextEdit::singleline(&mut auth.token)
                        .password(true)
                        .desired_width(f32::INFINITY),
                )
                .changed();
        }
        AuthMode::Basic => {
            Grid::new("basic_auth").num_columns(2).show(ui, |ui| {
                ui.label("Username");
                changed |= ui.text_edit_singleline(&mut auth.username).changed();
                ui.end_row();
                ui.label("Password");
                changed |= ui
                    .add(TextEdit::singleline(&mut auth.password).password(true))
                    .changed();
                ui.end_row();
            });
        }
    }
    changed
}

fn pairs(ui: &mut Ui, rows: &mut Vec<Pair>, kind: Bulk, result: &mut Result) {
    ui.horizontal(|ui| {
        if ui.button("Add row").clicked() {
            rows.push(Pair::new("", ""));
            result.changed = true;
        }
        if ui.button("Bulk paste…").clicked() {
            result.command = Some(Command::Bulk(kind));
        }
    });
    let mut remove = None;
    let width = ((ui.available_width() - 84.0) / 2.0).max(85.0);
    Grid::new(kind.label())
        .num_columns(4)
        .striped(true)
        .show(ui, |ui| {
            ui.label("");
            ui.label(theme::subdued("Name"));
            ui.label(theme::subdued("Value"));
            ui.end_row();
            for (index, row) in rows.iter_mut().enumerate() {
                ui.push_id(index, |ui| {
                    result.changed |= ui
                        .checkbox(&mut row.enabled, "")
                        .on_hover_text("Include row in request")
                        .changed();
                    result.changed |= ui
                        .add(TextEdit::singleline(&mut row.key).desired_width(width))
                        .changed();
                    result.changed |= ui
                        .add(
                            TextEdit::singleline(&mut row.value)
                                .desired_width(width)
                                .password(
                                    matches!(kind, Bulk::Headers)
                                        && rota::sharing::sensitive_name(&row.key),
                                ),
                        )
                        .changed();
                    if ui
                        .button(RichText::new("×").size(17.0))
                        .on_hover_text("Remove row")
                        .clicked()
                    {
                        remove = Some(index);
                    }
                });
                ui.end_row();
            }
        });
    if let Some(index) = remove {
        rows.remove(index);
        result.changed = true;
    }
}
