use eframe::egui::{Grid, TextEdit, Ui};

use crate::theme;

use super::{Action, ResultState, confirm_controls, show_feedback};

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

pub(super) fn variable_dialog(ui: &mut Ui, draft: &mut VariableDraft, output: &mut ResultState) {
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
