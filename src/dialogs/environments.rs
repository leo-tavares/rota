use std::collections::HashSet;

use eframe::egui::{ComboBox, Grid, ScrollArea, TextEdit, Ui};
use rota::model::{Environment, State, Variable, id, unique_name};

use crate::theme;

use super::{Action, ResultState, show_feedback};

pub struct Manager {
    selected: String,
    draft: Option<Environment>,
    feedback: String,
    delete: bool,
}

impl Manager {
    pub fn new(selected: String) -> Self {
        Self {
            selected,
            draft: None,
            feedback: String::new(),
            delete: false,
        }
    }

    fn select(&mut self, state: &State, id: String) {
        self.draft = state.environment(&id).cloned();
        self.selected = id;
        self.delete = false;
        self.feedback.clear();
    }
}

pub fn show(ui: &mut Ui, state: &mut State, manager: &mut Manager, result: &mut ResultState) {
    if manager.draft.is_none() && !state.environments.is_empty() {
        let id = state
            .environment(&manager.selected)
            .unwrap_or(&state.environments[0])
            .id
            .clone();
        manager.select(state, id);
    }
    let saved = state.environment(&manager.selected);
    let mut next = manager.selected.clone();
    let label = saved.map_or("Choose an environment", |env| &env.name);
    ui.horizontal(|ui| {
        ComboBox::from_id_salt("environment_manager")
            .selected_text(label)
            .width(220.0)
            .show_ui(ui, |ui| {
                for env in &state.environments {
                    ui.selectable_value(&mut next, env.id.clone(), &env.name);
                }
            });
        if let Some(env) = saved {
            if ui.button("Export…").clicked() {
                result.close(Some(Action::ExportEnvironment(env.id.clone())));
            }
            if ui.button("Delete…").clicked() {
                manager.delete = true;
            }
        }
        if ui.button("New environment").clicked() {
            let draft = Environment {
                id: id(),
                name: unique_name(
                    "New environment",
                    state.environments.iter().map(|env| env.name.as_str()),
                ),
                variables: Vec::new(),
            };
            next.clone_from(&draft.id);
            manager.draft = Some(draft);
            manager.selected.clone_from(&next);
            manager.feedback.clear();
            manager.delete = false;
        }
    });
    if next != manager.selected {
        manager.select(state, next);
    }
    if manager.delete {
        ui.horizontal(|ui| {
            ui.label("Delete this environment?");
            if ui.button("Delete").clicked() {
                state.delete_environment(&manager.selected);
                manager.select(state, String::new());
                result.changed = true;
            }
            if ui.button("Keep").clicked() {
                manager.delete = false;
            }
        });
        return;
    }
    let Some(draft) = manager.draft.as_mut() else {
        ui.label(theme::subdued(
            "Create or import an environment to reuse variables.",
        ));
        if ui.button("Done").clicked() {
            result.close(None);
        }
        return;
    };
    ui.horizontal(|ui| {
        ui.label("Name");
        ui.add(TextEdit::singleline(&mut draft.name).desired_width(268.0));
        if ui.button("Add variable").clicked() {
            draft.variables.push(Variable::default());
        }
    });
    let mut remove = None;
    ScrollArea::vertical().max_height(290.0).show(ui, |ui| {
        Grid::new("environment_variables")
            .num_columns(4)
            .striped(true)
            .show(ui, |ui| {
                for label in ["Variable", "Value", "Secret", ""] {
                    ui.label(theme::subdued(label));
                }
                ui.end_row();
                for (index, row) in draft.variables.iter_mut().enumerate() {
                    ui.push_id(index, |ui| {
                        ui.add(TextEdit::singleline(&mut row.key).desired_width(164.0));
                        ui.add(
                            TextEdit::singleline(&mut row.value)
                                .desired_width(237.0)
                                .password(row.secret),
                        );
                        ui.checkbox(&mut row.secret, "");
                        if theme::remove_button(ui, "Remove variable").clicked() {
                            remove = Some(index);
                        }
                    });
                    ui.end_row();
                }
            });
    });
    if let Some(index) = remove {
        draft.variables.remove(index);
    }
    show_feedback(ui, &manager.feedback);
    ui.horizontal(|ui| {
        if theme::primary(ui, "Save", true, 0.0).clicked() {
            match validate(draft) {
                Ok(()) => {
                    let mut saved = draft.clone();
                    saved.name = unique_name(
                        saved.name.trim(),
                        state
                            .environments
                            .iter()
                            .filter(|env| env.id != saved.id)
                            .map(|env| env.name.as_str()),
                    );
                    saved
                        .variables
                        .retain(|row| !(row.key.trim().is_empty() && row.value.is_empty()));
                    for row in &mut saved.variables {
                        row.key = row.key.trim().to_owned();
                    }
                    if let Some(env) = state.environments.iter_mut().find(|env| env.id == saved.id)
                    {
                        *env = saved.clone();
                    } else {
                        state.environments.push(saved.clone());
                    }
                    *draft = saved;
                    manager.feedback = "Environment saved.".into();
                    result.changed = true;
                }
                Err(error) => manager.feedback = error,
            }
        }
        if ui.button("Done").clicked() {
            result.close(None);
        }
    });
}

fn validate(draft: &Environment) -> Result<(), String> {
    if draft.name.trim().is_empty() {
        return Err("Enter an environment name.".into());
    }
    let mut keys = HashSet::new();
    for row in &draft.variables {
        let name = row.key.trim();
        if name.is_empty() && row.value.is_empty() {
            continue;
        }
        if name.is_empty() || name.contains(['{', '}', '\r', '\n']) {
            return Err("Enter a variable name without braces or line breaks.".into());
        }
        if !keys.insert(name) {
            return Err(format!("Duplicate variable: {name}"));
        }
    }
    Ok(())
}
