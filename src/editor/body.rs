use eframe::egui::{
    ComboBox, TextEdit, Ui,
    text::{CCursor, CCursorRange},
};
use rota::model::{BodyKind, Request};

use crate::theme;

use super::{Bulk, Editor, Result, rows::pairs};

pub(super) fn show(ui: &mut Ui, request: &mut Request, editor: &mut Editor, result: &mut Result) {
    ComboBox::from_id_salt("body_kind")
        .selected_text(request.body_kind.label())
        .show_ui(ui, |ui| {
            for kind in BodyKind::ALL {
                result.changed |= ui
                    .selectable_value(&mut request.body_kind, kind, kind.label())
                    .changed();
            }
        });
    match request.body_kind {
        BodyKind::None => {
            ui.label(theme::subdued("This request has no body."));
        }
        BodyKind::Form => pairs(ui, &mut request.form, Bulk::Form, result),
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
                            .hint_text(theme::subdued("File path")),
                    )
                    .changed();
            });
        }
        BodyKind::Json | BodyKind::Text => {
            let mut output = TextEdit::multiline(&mut request.body)
                .code_editor()
                .desired_width(f32::INFINITY)
                .desired_rows(6)
                .hint_text(theme::subdued("Request body"))
                .show(ui);
            result.changed |= output.response.changed();
            if let Some(position) = editor.json_cursor.take() {
                let position = request.body[..position.min(request.body.len())]
                    .chars()
                    .count();
                output
                    .state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(position))));
                output.state.store(ui.ctx(), output.response.id);
                output.response.request_focus();
                output.response.scroll_to_me(None);
            }
        }
    }
}
