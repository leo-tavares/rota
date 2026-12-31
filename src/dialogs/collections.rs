use eframe::egui::{self, ScrollArea, TextEdit, Ui};
use rota::model::{Kind, Node, State, unique_name};

use crate::theme;

use super::{Action, NameAction, ResultState, confirm_controls, show_feedback};

pub(super) fn name_dialog(
    ui: &mut Ui,
    state: &mut State,
    action: &NameAction,
    name: &mut String,
    feedback: &mut String,
    focus: &mut bool,
    output: &mut ResultState,
) {
    let response = ui.add(
        TextEdit::singleline(name)
            .hint_text(theme::subdued("Name"))
            .desired_width(f32::INFINITY),
    );
    if *focus {
        response.request_focus();
        *focus = false;
    }
    let enter = response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
    show_feedback(ui, feedback);
    let label = if matches!(action, NameAction::New { .. }) {
        "Create"
    } else {
        "Save"
    };
    if confirm_controls(ui, label, output) || enter {
        let name = name.trim();
        if name.is_empty() {
            *feedback = "Enter a name.".into();
            return;
        }
        let result = match action {
            NameAction::New { kind, parent } => {
                let mut parent = parent.clone();
                if *kind != Kind::Collection && parent.is_none() {
                    parent = state.roots.first().map(|root| root.id.clone());
                    if parent.is_none() {
                        parent = state
                            .insert(Node::new(Kind::Collection, "My collection"), None)
                            .ok();
                    }
                }
                state.insert(Node::new(*kind, name), parent.as_deref())
            }
            NameAction::Rename(id) => {
                let path = state.path(id);
                let parent = path.iter().rev().nth(1).map(|node| node.id.clone());
                let siblings = state.siblings_mut(parent.as_deref());
                if let Some(siblings) = siblings {
                    let name = unique_name(
                        name,
                        siblings
                            .iter()
                            .filter(|node| node.id != *id)
                            .map(|node| node.name.as_str()),
                    );
                    if let Some(node) = siblings.iter_mut().find(|node| node.id == *id) {
                        node.name = name;
                    }
                    Ok(id.clone())
                } else {
                    Err("Item not found.".into())
                }
            }
        };
        match result {
            Ok(id) => {
                output.changed = true;
                output.close(Some(Action::Select(id)));
            }
            Err(error) => *feedback = error,
        }
    }
}

pub(super) fn move_dialog(
    ui: &mut Ui,
    state: &mut State,
    id: &str,
    destination: &mut String,
    feedback: &mut String,
    output: &mut ResultState,
) {
    fn parents(items: &[Node], source: &str, base: &str, choices: &mut Vec<(String, String)>) {
        for item in items {
            if item.id == source || item.kind() == Kind::Request {
                continue;
            }
            let name = if base.is_empty() {
                item.name.clone()
            } else {
                format!("{base} / {}", item.name)
            };
            choices.push((item.id.clone(), name.clone()));
            parents(item.children(), source, &name, choices);
        }
    }
    let mut choices = Vec::new();
    parents(&state.roots, id, "", &mut choices);
    ui.label(theme::subdued("Select a destination"));
    ScrollArea::vertical().max_height(235.0).show(ui, |ui| {
        for (parent, path) in choices {
            ui.selectable_value(destination, parent, path);
        }
    });
    show_feedback(ui, feedback);
    if confirm_controls(ui, "Move", output) {
        match state.move_node(id, destination) {
            Ok(()) => {
                output.changed = true;
                output.close(Some(Action::Select(id.into())));
            }
            Err(error) => *feedback = error,
        }
    }
}

pub(super) fn delete_dialog(
    ui: &mut Ui,
    state: &mut State,
    id: &str,
    name: &str,
    output: &mut ResultState,
) {
    ui.label(format!("Delete “{name}” and any items it contains?"));
    if confirm_controls(ui, "Delete", output)
        && let Some(mut removed) = state.remove(id)
    {
        let mut ids = Vec::new();
        removed.visit_mut(&mut |node| ids.push(node.id.clone()));
        if ids.contains(&state.selected) {
            state.selected.clear();
        }
        output.changed = true;
        output.close(Some(Action::Removed(ids)));
    }
}
