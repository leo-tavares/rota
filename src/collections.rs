use std::collections::HashSet;

use eframe::egui::{RichText, ScrollArea, TextEdit, Ui};
use rota::{
    model::{Kind, Node},
    sharing::Selection,
};

use crate::{
    app::App,
    dialogs::{Dialog, NameAction},
    theme,
};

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
        ui.heading("Collections");
        ui.with_layout(
            eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
            |ui| {
                ui.menu_button("New", |ui| {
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
    ui.add(
        TextEdit::singleline(&mut app.filter)
            .hint_text("Filter by name")
            .desired_width(f32::INFINITY),
    );
    ui.separator();
    let filter = app.filter.trim().to_lowercase();
    let mut open = std::mem::take(&mut app.open_folders);
    let mut has_match = false;
    ScrollArea::vertical()
        .auto_shrink([false, false])
        .show(ui, |ui| {
            for node in &app.state().roots {
                has_match |= tree(ui, node, &selected, &filter, 0, &mut open, &mut event);
            }
            if !has_match && !filter.is_empty() {
                ui.label(theme::subdued("No matching items."));
            }
            if app.state().roots.is_empty() {
                ui.label(theme::subdued("Create or import a collection."));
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

fn tree(
    ui: &mut Ui,
    node: &Node,
    selected: &str,
    filter: &str,
    depth: usize,
    open: &mut HashSet<String>,
    event: &mut Option<Event>,
) -> bool {
    if !matches_filter(node, filter) {
        return false;
    }
    let expanded = open.contains(&node.id) || !filter.is_empty();
    let request = node.request();
    ui.push_id(&node.id, |ui| {
        ui.horizontal(|ui| {
            ui.add_space((depth.min(14) * 11) as f32);
            if let Some(request) = request {
                let method = request.method.chars().take(7).collect::<String>();
                ui.label(
                    RichText::new(method)
                        .monospace()
                        .small()
                        .color(theme::ACCENT),
                );
            } else if ui
                .small_button(if expanded { "−" } else { "+" })
                .on_hover_text("Expand or collapse")
                .clicked()
            {
                if expanded {
                    open.remove(&node.id);
                } else {
                    open.insert(node.id.clone());
                }
            }
            let name = ui.selectable_label(selected == node.id, &node.name);
            if name.clicked() {
                *event = Some(Event::Select(node.id.clone()));
            }
            if name.double_clicked() && request.is_none() {
                if expanded {
                    open.remove(&node.id);
                } else {
                    open.insert(node.id.clone());
                }
            }
            name.context_menu(|ui| menu(ui, node, event));
            if selected == node.id {
                ui.menu_button("…", |ui| menu(ui, node, event));
            }
        });
    });
    if expanded {
        for child in node.children() {
            tree(ui, child, selected, filter, depth + 1, open, event);
        }
    }
    true
}

fn matches_filter(node: &Node, filter: &str) -> bool {
    filter.is_empty()
        || node.name.to_lowercase().contains(filter)
        || node
            .children()
            .iter()
            .any(|node| matches_filter(node, filter))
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
            Ok(new_id) => app.select(new_id),
            Err(error) => app.notify(error, true),
        },
        Operation::Delete => {
            let name = path.last().unwrap().name.clone();
            app.dialog = Some(Dialog::Delete { id, name });
        }
        Operation::Export => app.export(Selection::Item(id)),
    }
}
