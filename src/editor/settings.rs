use eframe::egui::{ComboBox, Grid, TextEdit, Ui};
use rota::model::{Auth, AuthMode, INHERIT, NONE, State};

use crate::theme;

pub fn environment_combo(ui: &mut Ui, salt: &str, value: &mut String, state: &State) -> bool {
    pick_environment(
        ui,
        salt,
        value,
        &environment_choices(state, false),
        ui.available_width(),
    )
}

pub(super) fn environment_choices(state: &State, inherit: bool) -> Vec<(String, String)> {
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

pub(super) fn pick_environment(
    ui: &mut Ui,
    salt: &str,
    value: &mut String,
    options: &[(String, String)],
    width: f32,
) -> bool {
    let mut changed = false;
    let label = options
        .iter()
        .find(|(id, _)| id == value)
        .map_or("No environment", |(_, name)| name);
    theme::combo_box(salt)
        .selected_text(label)
        .width(width)
        .truncate()
        .show_ui(ui, |ui| {
            for (id, name) in options {
                changed |= ui.selectable_value(value, id.clone(), name).changed();
            }
        });
    changed
}

pub(super) fn auth(ui: &mut Ui, auth: &mut Auth, effective: &str) -> bool {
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
