mod body;
mod rows;
mod settings;

use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui};
use rota::{model::State, request::METHODS};

use crate::theme::{self, CONTROL_HEIGHT, GAP};

use rows::pairs;
pub use settings::environment_combo;
use settings::{auth, environment_choices, pick_environment};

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
    busy: Option<&str>,
) -> Result {
    let mut result = Result {
        changed: false,
        command: None,
    };
    let path = state.path(selected);
    let Some(item) = path.last() else {
        return result;
    };
    let effective_auth = State::auth_source(&path).map_or("No Auth".into(), |node| {
        format!("{} from {}", node.auth.mode.label(), node.name)
    });
    let environment_id = state.active_env(&path).to_owned();
    let environment_name = state
        .environment(&environment_id)
        .map_or("No environment".into(), |env| env.name.clone());
    let environments = environment_choices(state, true);
    let kind = item.kind();
    let node = state.node_mut(selected).unwrap();
    let is_request = node.request().is_some();
    if let Some(request) = node.request_mut() {
        ui.horizontal(|ui| {
            let custom = !METHODS.contains(&request.method.as_str());
            let mut focus_custom = false;
            theme::combo_box("set_method")
                .selected_text(
                    theme::emphasis(if custom { "Custom" } else { &request.method })
                        .color(theme::ACCENT),
                )
                .width(95.0)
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
                        .desired_width(108.0)
                        .min_size(egui::vec2(0.0, CONTROL_HEIGHT))
                        .vertical_align(egui::Align::Center)
                        .hint_text(theme::subdued("Method name")),
                );
                if focus_custom {
                    input.request_focus();
                }
                result.changed |= input.changed();
            }
            let sending = busy == Some(selected);
            let button = if sending { "Cancel" } else { "Send" };
            let action_width = 90.0;
            let width = ui.available_width() - GAP - action_width;
            result.changed |= ui
                .add_sized(
                    [width, CONTROL_HEIGHT],
                    TextEdit::singleline(&mut request.url)
                        .font(egui::TextStyle::Monospace)
                        .hint_text(theme::subdued("https://api.example.com"))
                        .margin(egui::Margin::symmetric(8, 4))
                        .vertical_align(egui::Align::Center),
                )
                .changed();
            let response = if sending {
                ui.add(egui::Button::new(button).min_size(egui::vec2(action_width, CONTROL_HEIGHT)))
            } else {
                theme::primary(ui, button, busy.is_none(), action_width)
            };
            if response
                .on_hover_text(if sending {
                    "Cancel this request"
                } else {
                    "Ctrl+Enter to send"
                })
                .on_disabled_hover_text("Wait for the active request or cancel it first.")
                .clicked()
            {
                result.command = Some(if sending {
                    Command::Cancel
                } else {
                    Command::Send
                });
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
                if ui.button("Edit variable").clicked() {
                    result.command = Some(Command::EditVariable(key.clone()));
                }
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Missing {key} in {environment_name}"))
                            .color(theme::WARNING),
                    )
                    .truncate(),
                );
            });
        }
    } else {
        ui.label(theme::subdued(format!("{} settings", kind.label())));
    }

    if !is_request && !matches!(editor.tab, Tab::Auth | Tab::Environment) {
        editor.tab = Tab::Auth;
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let width = ((ui.available_width() - 16.0) / 5.0).min(100.0);
        for (tab, name) in [
            (Tab::Params, "Params"),
            (Tab::Headers, "Headers"),
            (Tab::Body, "Body"),
            (Tab::Auth, "Auth"),
            (Tab::Environment, "Environment"),
        ] {
            if (is_request || matches!(tab, Tab::Auth | Tab::Environment))
                && theme::tab(ui, editor.tab == tab, name, width).clicked()
            {
                editor.tab = tab;
            }
        }
    });
    ui.separator();
    ScrollArea::vertical()
        .id_salt(("request_fields", selected, editor.tab as u8))
        .auto_shrink([false, false])
        .show(ui, |ui| match editor.tab {
            Tab::Auth => result.changed |= auth(ui, &mut node.auth, &effective_auth),
            Tab::Environment => {
                ui.label("Environment");
                result.changed |=
                    pick_environment(ui, "node_environment", &mut node.env, &environments, 166.0);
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
                    Tab::Body => body::show(ui, request, editor, &mut result),
                    _ => {}
                }
            }
        });
    result
}
