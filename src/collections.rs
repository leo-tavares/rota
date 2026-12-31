use std::collections::HashSet;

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
        ui.label(RichText::new("Collections").size(16.0).strong());
        ui.with_layout(
            eframe::egui::Layout::right_to_left(eframe::egui::Align::Center),
            |ui| {
                theme::quiet_controls(ui, |ui| {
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
                    })
                });
            },
        );
    });
    ui.add(
        TextEdit::singleline(&mut app.filter)
            .min_size(egui::vec2(0.0, theme::CONTROL_HEIGHT))
            .margin(egui::Margin::symmetric(8, 4))
            .vertical_align(egui::Align::Center)
            .hint_text(theme::subdued("Filter by name"))
            .desired_width(f32::INFINITY),
    );
    ui.add_space(2.0);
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
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.add_space((depth.min(5) * 8) as f32);
            let active = selected == node.id;
            if let Some(request) = request {
                let method = RichText::new(&request.method)
                    .monospace()
                    .size(11.0)
                    .color(theme::ACCENT);
                ui.add_sized(
                    [48.0, theme::CONTROL_HEIGHT],
                    egui::Label::new(method).truncate(),
                );
            } else {
                let toggle = theme::quiet_controls(ui, |ui| {
                    ui.add_enabled(
                        filter.is_empty(),
                        egui::Button::new("").min_size(egui::vec2(24.0, theme::CONTROL_HEIGHT)),
                    )
                });
                let label = if expanded { "Collapse" } else { "Expand" };
                ui.ctx().accesskit_node_builder(toggle.id, |data| {
                    data.set_label(format!("{label} {}", node.name))
                });
                let center = toggle.rect.center();
                let offsets = if expanded {
                    [(-4., -2.), (0., 2.), (4., -2.)]
                } else {
                    [(-2., -4.), (2., 0.), (-2., 4.)]
                };
                let points = offsets.map(|(x, y)| center + egui::vec2(x, y));
                ui.painter().add(egui::Shape::line(
                    points.to_vec(),
                    egui::Stroke::new(1.6_f32, theme::MUTED),
                ));
                if toggle.on_hover_text(label).clicked() && filter.is_empty() {
                    if expanded {
                        open.remove(&node.id);
                    } else {
                        open.insert(node.id.clone());
                    }
                }
            }
            let width = (ui.available_width() - 38.0).max(45.0);
            let label = if active {
                RichText::new(&node.name).strong().color(theme::ACCENT)
            } else {
                RichText::new(&node.name)
            };
            let name = ui
                .allocate_ui_with_layout(
                    egui::vec2(width, theme::CONTROL_HEIGHT),
                    egui::Layout::top_down_justified(egui::Align::Min),
                    |ui| {
                        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
                        theme::quiet_controls(ui, |ui| {
                            ui.add(egui::SelectableLabel::new(active, label))
                        })
                    },
                )
                .inner;
            let text_width = ui
                .painter()
                .layout_no_wrap(
                    node.name.clone(),
                    egui::TextStyle::Button.resolve(ui.style()),
                    theme::TEXT,
                )
                .size()
                .x;
            let name = if text_width + 16.0 > width {
                name.on_hover_text(&node.name)
            } else {
                name
            };
            ui.ctx().accesskit_node_builder(name.id, |data| {
                data.set_role(egui::accesskit::Role::TreeItem);
                data.set_selected(active);
                data.set_label(node.name.as_str());
                if request.is_none() {
                    data.set_expanded(expanded);
                }
            });
            if active {
                ui.painter().rect_stroke(
                    name.rect,
                    5,
                    egui::Stroke::new(1.0_f32, theme::ACCENT),
                    egui::StrokeKind::Inside,
                );
            }
            if name.has_focus()
                || (active
                    && ui.memory(|mem| {
                        mem.focused().is_none()
                            && !mem.any_popup_open()
                            && mem.top_modal_layer().is_none()
                    }))
            {
                if name.has_focus() && request.is_none() && filter.is_empty() {
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight))
                    {
                        open.insert(node.id.clone());
                    }
                    if ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft))
                    {
                        open.remove(&node.id);
                    }
                }
                if request.is_some()
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::D))
                {
                    *event = Some(Event::Operation(node.id.clone(), Operation::Duplicate));
                }
                if node.kind() != Kind::Collection
                    && ui.input_mut(|i| i.consume_key(egui::Modifiers::CTRL, egui::Key::M))
                {
                    *event = Some(Event::Operation(node.id.clone(), Operation::Move));
                }
            }
            if name.clicked() {
                name.request_focus();
                *event = Some(Event::Select(node.id.clone()));
            }
            if name.double_clicked() && request.is_none() && filter.is_empty() {
                if expanded {
                    open.remove(&node.id);
                } else {
                    open.insert(node.id.clone());
                }
            }
            name.context_menu(|ui| menu(ui, node, event));
            let options = theme::quiet_controls(ui, |ui| {
                egui::menu::menu_custom_button(
                    ui,
                    egui::Button::new(theme::subdued("…"))
                        .min_size(egui::vec2(30.0, theme::CONTROL_HEIGHT)),
                    |ui| menu(ui, node, event),
                )
                .response
            });
            ui.ctx().accesskit_node_builder(options.id, |data| {
                data.set_label(format!("Options for {}", node.name))
            });
            options.on_hover_text("Options");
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
