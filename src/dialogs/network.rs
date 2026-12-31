use eframe::egui::{ComboBox, Grid, TextEdit, Ui};
use rota::{
    model::{ProxyScheme, ProxySettings, State},
    request::{self, Approval},
};

use crate::theme;

use super::{Action, ResultState, confirm_controls, show_feedback};

pub(super) fn approval_dialog(
    ui: &mut Ui,
    id: &str,
    approval: &Approval,
    output: &mut ResultState,
) {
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

pub(super) fn proxy_dialog(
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
