use eframe::egui::{self, TextEdit, Ui};
use rota::model::Pair;

use crate::theme::{self, CONTROL_HEIGHT, GAP};

use super::{Bulk, Command, Result};

pub(super) fn pairs(ui: &mut Ui, rows: &mut Vec<Pair>, kind: Bulk, result: &mut Result) {
    if rows.is_empty() {
        let empty = match kind {
            Bulk::Params => "No query parameters",
            Bulk::Headers => "No request headers",
            Bulk::Form => "No form fields",
        };
        ui.label(theme::subdued(empty));
    }
    let mut remove = None;
    let toggle_width = CONTROL_HEIGHT;
    let available = ui.available_width() - toggle_width - CONTROL_HEIGHT - GAP * 3.0;
    let key_width = available * 0.4;
    let value_width = available - key_width;
    let margin = egui::Margin::symmetric(8, 4);
    if !rows.is_empty() {
        ui.horizontal(|ui| {
            ui.add_sized(
                [toggle_width, 20.0],
                egui::Label::new(theme::emphasis("Use").size(12.0).color(theme::MUTED)),
            );
            for (heading, width) in [("Name", key_width), ("Value", value_width)] {
                ui.allocate_ui_with_layout(
                    egui::vec2(width, 20.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.set_min_width(width);
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(f32::from(margin.left));
                        ui.label(theme::emphasis(heading).size(12.0).color(theme::MUTED));
                    },
                );
            }
        });
    }
    for (index, row) in rows.iter_mut().enumerate() {
        ui.push_id(index, |ui| {
            ui.horizontal(|ui| {
                let enabled = ui
                    .allocate_ui_with_layout(
                        egui::vec2(toggle_width, CONTROL_HEIGHT),
                        egui::Layout::centered_and_justified(egui::Direction::LeftToRight),
                        |ui| {
                            ui.set_min_width(toggle_width);
                            theme::include_checkbox(ui, &mut row.enabled)
                        },
                    )
                    .inner
                    .on_hover_text("Include row in request");
                ui.ctx().accesskit_node_builder(enabled.id, |node| {
                    node.set_label(format!("Include row {}", index + 1))
                });
                result.changed |= enabled.changed();

                let secret =
                    matches!(kind, Bulk::Headers) && rota::sharing::sensitive_name(&row.key);
                for (label, value, password, width) in [
                    ("Name", &mut row.key, false, key_width),
                    ("Value", &mut row.value, secret, value_width),
                ] {
                    let field = ui.add_sized(
                        [width, CONTROL_HEIGHT],
                        TextEdit::singleline(value)
                            .margin(margin)
                            .vertical_align(egui::Align::Center)
                            .hint_text(theme::subdued(label))
                            .password(password),
                    );
                    ui.ctx().accesskit_node_builder(field.id, |node| {
                        node.set_label(format!("{label}, row {}", index + 1))
                    });
                    result.changed |= field.changed();
                }
                if theme::remove_button(ui, "Remove row").clicked() {
                    remove = Some(index);
                }
            });
        });
    }
    if let Some(index) = remove {
        rows.remove(index);
        result.changed = true;
    }
    theme::quiet_controls(ui, |ui| {
        ui.horizontal(|ui| {
            let add = match kind {
                Bulk::Params => "+ Add parameter",
                Bulk::Headers => "+ Add header",
                Bulk::Form => "+ Add field",
            };
            if ui.button(theme::subdued(add)).clicked() {
                rows.push(Pair::new("", ""));
                result.changed = true;
            }
            if ui.button(theme::subdued("Bulk paste…")).clicked() {
                result.command = Some(Command::Bulk(kind));
            }
        });
    });
}
