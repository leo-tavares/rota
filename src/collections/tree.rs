use std::collections::HashSet;

use eframe::egui::{self, RichText, Ui};
use rota::model::{Kind, Node};

use crate::theme;

use super::{Event, Operation, menu};

pub(super) fn tree(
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
    let active = selected == node.id;
    ui.push_id(&node.id, |ui| {
        let background = ui.painter().add(egui::Shape::Noop);
        let row = ui
            .horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.add_space((depth.min(5) * 12) as f32);
                if let Some(request) = request {
                    item_icon(ui, Kind::Request);
                    let method = RichText::new(&request.method)
                        .monospace()
                        .size(11.0)
                        .color(theme::MINT);
                    ui.add_sized(
                        [32.0, theme::CONTROL_HEIGHT],
                        egui::Label::new(method).truncate(),
                    );
                } else {
                    let toggle = ui.add_enabled(
                        filter.is_empty(),
                        egui::Button::new("")
                            .frame(false)
                            .min_size(egui::vec2(13.0, theme::CONTROL_HEIGHT)),
                    );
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
                        egui::Stroke::new(1.1_f32, theme::NAV_MUTED),
                    ));
                    if toggle.on_hover_text(label).clicked() && filter.is_empty() {
                        if expanded {
                            open.remove(&node.id);
                        } else {
                            open.insert(node.id.clone());
                        }
                    }
                    item_icon(ui, node.kind());
                }
                let width = ui.available_width() - 24.0;
                let name = ui
                    .allocate_ui_with_layout(
                        egui::vec2(width, theme::CONTROL_HEIGHT),
                        egui::Layout::top_down_justified(egui::Align::Min),
                        |ui| {
                            ui.spacing_mut().button_padding.x = 0.0;
                            ui.add(egui::Button::new(&node.name).frame(false).truncate())
                        },
                    )
                    .inner;
                let text_width = ui
                    .painter()
                    .layout_no_wrap(
                        node.name.clone(),
                        egui::TextStyle::Button.resolve(ui.style()),
                        theme::NAV_TEXT,
                    )
                    .size()
                    .x;
                let name = if text_width > width {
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
                if name.has_focus()
                    || (active
                        && ui.memory(|mem| {
                            mem.focused().is_none()
                                && !mem.any_popup_open()
                                && mem.top_modal_layer().is_none()
                        }))
                {
                    if name.has_focus() && request.is_none() && filter.is_empty() {
                        if ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight)
                        }) {
                            open.insert(node.id.clone());
                        }
                        if ui.input_mut(|i| {
                            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft)
                        }) {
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
                let options = egui::menu::menu_custom_button(
                    ui,
                    egui::Button::new(RichText::new("…").color(theme::NAV_MUTED))
                        .frame(false)
                        .min_size(egui::vec2(22.0, theme::CONTROL_HEIGHT)),
                    |ui| menu(ui, node, event),
                )
                .response;
                ui.ctx().accesskit_node_builder(options.id, |data| {
                    data.set_label(format!("Options for {}", node.name))
                });
                options.on_hover_text("Options");
            })
            .response
            .rect;
        if active || ui.rect_contains_pointer(row) {
            let fill = if active {
                theme::NAV_SELECTED
            } else {
                ui.visuals().faint_bg_color
            };
            ui.painter()
                .set(background, egui::Shape::rect_filled(row, 3, fill));
        }
    });
    if expanded {
        for child in node.children() {
            tree(ui, child, selected, filter, depth + 1, open, event);
        }
    }
    true
}

fn item_icon(ui: &mut Ui, kind: Kind) {
    let (rect, _) = ui.allocate_exact_size(
        egui::vec2(15.0, theme::CONTROL_HEIGHT),
        egui::Sense::hover(),
    );
    let center = rect.center();
    let stroke = egui::Stroke::new(
        1.0_f32,
        if kind == Kind::Collection {
            theme::MINT
        } else {
            theme::NAV_MUTED
        },
    );
    let offsets: &[(f32, f32)] = if kind == Kind::Request {
        &[(-5.0, 0.0), (4.0, 0.0), (0.0, -4.0), (4.0, 0.0), (0.0, 4.0)]
    } else {
        &[
            (-6.0, 5.0),
            (-6.0, -5.0),
            (-1.0, -5.0),
            (1.0, -3.0),
            (6.0, -3.0),
            (6.0, 5.0),
            (-6.0, 5.0),
        ]
    };
    ui.painter().add(egui::Shape::line(
        offsets
            .iter()
            .map(|&(x, y)| center + egui::vec2(x, y))
            .collect(),
        stroke,
    ));
}

fn matches_filter(node: &Node, filter: &str) -> bool {
    filter.is_empty()
        || node.name.to_lowercase().contains(filter)
        || node
            .children()
            .iter()
            .any(|node| matches_filter(node, filter))
}
