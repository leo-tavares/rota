mod tree;

use eframe::egui::{self, RichText, ScrollArea, TextEdit, Ui};
use rota::{
    model::{Kind, Node},
    sharing::Selection,
};

use crate::{
    app::App,
    dialogs::{Dialog, NameAction},
    theme,
};

use tree::tree;

#[derive(Clone, Copy)]
enum Operation {
    Rename,
    Move,
    Duplicate,
    Export,
    Delete,
    New(Kind),
}

enum Event {
    Select(String),
    Operation(String, Operation),
}

pub fn show(ui: &mut Ui, app: &mut App) {
    let mut event = None;
    let selected = app.state().selected.clone();
    ui.horizontal(|ui| {
        ui.label(
            theme::emphasis("Collections")
                .size(16.0)
                .color(theme::NAV_TEXT),
        );
        ui.with_layout(
            eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
            |ui| {
                ui.menu_button("+ New", |ui| {
                    for kind in [Kind::Collection, Kind::Folder, Kind::Request] {
                        choose(
                            ui,
                            kind.label(),
                            &selected,
                            Operation::New(kind),
                            &mut event,
                        );
                    }
                });
            },
        );
    });
    let filter_field = ui.add(
        TextEdit::singleline(&mut app.filter)
            .min_size(egui::vec2(0.0, theme::CONTROL_HEIGHT))
            .margin(egui::Margin {
                left: 29,
                right: 8,
                top: 4,
                bottom: 4,
            })
            .vertical_align(egui::Align::Center)
            .hint_text(RichText::new("Filter items").color(theme::NAV_MUTED))
            .desired_width(f32::INFINITY),
    );
    ui.ctx()
        .accesskit_node_builder(filter_field.id, |node| node.set_label("Filter items"));
    let lens = filter_field.rect.left_center() + egui::vec2(-16.0, -2.0);
    let stroke = egui::Stroke::new(1.3_f32, theme::NAV_MUTED);
    ui.painter().circle_stroke(lens, 4.0, stroke);
    ui.painter().line_segment(
        [lens + egui::vec2(3.0, 3.0), lens + egui::vec2(7.0, 7.0)],
        stroke,
    );
    ui.add_space(6.0);
    let filter = app.filter.trim().to_lowercase();
    let mut open = std::mem::take(&mut app.open_folders);
    let mut has_match = false;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            for node in &app.state().roots {
                has_match |= tree(ui, node, &selected, &filter, 0, &mut open, &mut event);
            }
            if !has_match && !filter.is_empty() {
                ui.colored_label(theme::NAV_MUTED, "No matching items.");
            }
            if app.state().roots.is_empty() {
                ui.colored_label(theme::NAV_MUTED, "Create or import a collection.");
            }
        });
    app.open_folders = open;
    if let Some(event) = event {
        match event {
            Event::Select(id) => app.select(id),
            Event::Operation(id, operation) => apply(app, id, operation),
        }
    }
}

pub fn editor_options(ui: &mut Ui, app: &mut App, id: &str, environment: &str) {
    let mut event = None;
    let mut show_environment = false;
    if let Some(node) = app.state().path(id).last() {
        let options = egui::menu::menu_custom_button(
            ui,
            egui::Button::new(theme::subdued("Options"))
                .frame(false)
                .min_size(egui::vec2(86.0, theme::CONTROL_HEIGHT)),
            |ui| {
                show_environment = ui.button(format!("Environment · {environment}")).clicked();
                if show_environment {
                    ui.close_menu();
                }
                ui.separator();
                menu(ui, node, &mut event);
            },
        );
        theme::chevron(
            ui,
            options.response.rect.center() + egui::vec2(32.0, 0.0),
            theme::MUTED,
        );
    }
    if show_environment {
        app.editor.tab = crate::editor::Tab::Environment;
    }
    if let Some(Event::Operation(id, operation)) = event {
        apply(app, id, operation);
    }
}

fn menu(ui: &mut Ui, node: &Node, event: &mut Option<Event>) {
    if node.kind() == Kind::Request {
        choose(ui, "Duplicate", &node.id, Operation::Duplicate, event);
    } else {
        choose(
            ui,
            "New request…",
            &node.id,
            Operation::New(Kind::Request),
            event,
        );
        choose(
            ui,
            "New folder…",
            &node.id,
            Operation::New(Kind::Folder),
            event,
        );
        ui.separator();
    }
    choose(ui, "Rename…", &node.id, Operation::Rename, event);
    if node.kind() != Kind::Collection {
        choose(ui, "Move to…", &node.id, Operation::Move, event);
    }
    choose(ui, "Export…", &node.id, Operation::Export, event);
    choose(ui, "Delete…", &node.id, Operation::Delete, event);
}

fn choose(ui: &mut Ui, label: &str, id: &str, operation: Operation, event: &mut Option<Event>) {
    if ui.button(label).clicked() {
        *event = Some(Event::Operation(id.into(), operation));
        ui.close_menu();
    }
}

fn apply(app: &mut App, id: String, operation: Operation) {
    let path = app.state().path(&id);
    match operation {
        Operation::New(kind) => {
            let parent = if kind == Kind::Collection {
                None
            } else {
                path.iter()
                    .rev()
                    .find(|node| node.kind() != Kind::Request)
                    .map(|node| node.id.clone())
            };
            app.dialog = Some(Dialog::Name {
                action: NameAction::New { kind, parent },
                name: String::new(),
                feedback: String::new(),
                focus: true,
            });
        }
        _ if path.is_empty() => {}
        Operation::Rename => {
            app.dialog = Some(Dialog::Name {
                action: NameAction::Rename(id),
                name: path.last().unwrap().name.clone(),
                feedback: String::new(),
                focus: true,
            });
        }
        Operation::Move => {
            app.dialog = Some(Dialog::Move {
                id,
                destination: String::new(),
                feedback: String::new(),
            })
        }
        Operation::Duplicate => match app.state_mut().duplicate_request(&id) {
            Ok(new_id) => {
                app.select(new_id);
            }
            Err(error) => app.notify(error, true),
        },
        Operation::Delete => {
            let name = path.last().unwrap().name.clone();
            app.dialog = Some(Dialog::Delete { id, name });
        }
        Operation::Export => app.export(Selection::Item(id)),
    }
}
