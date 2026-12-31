mod content;
mod search;

use eframe::egui::{self, Align, Key, Modifiers, RichText, ScrollArea, TextureHandle, Ui};
use rota::{
    response::{self, Mode, Preview, View},
    transport::Reply,
};

use crate::theme;

use content::{table, text, xml};
use search::{Search, search_bar};

#[derive(Default)]
pub struct Viewer {
    mode: Mode,
    cached: Option<View>,
    texture: Option<TextureHandle>,
    header_tab: bool,
    search: Search,
    selection: Option<Captured>,
    copy_feedback_until: f64,
}

#[derive(Clone)]
pub struct Captured {
    pub name: String,
    pub value: String,
}

impl Viewer {
    pub fn reset(&mut self) {
        self.cached = None;
        self.texture = None;
        self.copy_feedback_until = 0.0;
        self.selection = None;
        self.search.reindex = true;
    }
}

pub fn show(ui: &mut Ui, viewer: &mut Viewer, reply: &Reply, request: &str) -> Option<Captured> {
    let mut save = None;
    let mut copy = false;
    let now = ui.input(|input| input.time);
    let previous_tab = viewer.header_tab;
    let previous_mode = viewer.mode;
    ui.horizontal(|ui| {
        ui.label(theme::emphasis("Response").size(17.0));
        let (color, fill) = theme::status(reply.status);
        let status = format!("{} {}", reply.status, reply.reason);
        egui::Frame::new()
            .fill(fill)
            .corner_radius(4)
            .inner_margin(egui::Margin::symmetric(8, 4))
            .show(ui, |ui| {
                ui.set_max_width((ui.available_width() - 144.0).clamp(95.0, 240.0));
                ui.add(egui::Label::new(RichText::new(&status).size(12.0).color(color)).truncate())
                    .on_hover_text(&status);
            });
        let unit = if reply.data.len() < 1024 {
            format!("{} B", reply.data.len())
        } else {
            format!("{:.1} KiB", reply.data.len() as f32 / 1024.0)
        };
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(
                theme::subdued(format!(
                    "{} ms   ·   {unit}{}",
                    reply.elapsed.as_millis(),
                    if reply.truncated { "+" } else { "" }
                ))
                .monospace()
                .size(12.0),
            );
        });
    });
    ui.horizontal(|ui| {
        if theme::tab(ui, !viewer.header_tab, "Body", 94.0).clicked() {
            viewer.header_tab = false;
        }
        let headers = format!("Headers ({})", reply.headers.len());
        if theme::tab(ui, viewer.header_tab, &headers, 97.0).clicked() {
            viewer.header_tab = true;
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            theme::quiet_controls(ui, |ui| {
                let copied = now < viewer.copy_feedback_until;
                let copy_button = ui.add(
                    egui::Button::new(theme::subdued(if copied { "Copied" } else { "Copy" }))
                        .min_size(egui::vec2(60.0, theme::CONTROL_HEIGHT)),
                );
                copy = copy_button
                    .on_hover_text("Copy the current response view")
                    .clicked();
                if ui
                    .selectable_label(viewer.search.open, theme::subdued("Search"))
                    .on_hover_text("Find in response (Ctrl+F)")
                    .clicked()
                {
                    viewer.search.open = !viewer.search.open;
                    viewer.search.focus = viewer.search.open;
                    if !viewer.search.open {
                        viewer.search.found.clear();
                        viewer.search.reindex = true;
                    }
                }
            });
            if !viewer.header_tab {
                let label = if viewer.mode == Mode::Auto {
                    let view = viewer
                        .cached
                        .get_or_insert_with(|| response::view(reply, viewer.mode));
                    format!("Auto · {}", view.mode.label())
                } else {
                    viewer.mode.label().into()
                };
                let response = theme::combo_box("response_format")
                    .selected_text(label)
                    .width(138.0_f32.min(ui.available_width()))
                    .truncate()
                    .show_ui(ui, |ui| {
                        for mode in Mode::ALL {
                            ui.selectable_value(&mut viewer.mode, mode, mode.label());
                        }
                    })
                    .response;
                response.on_hover_text("Response format");
            }
        });
    });
    if previous_mode != viewer.mode {
        viewer.reset();
    }
    if previous_tab != viewer.header_tab {
        viewer.search.reindex = true;
        viewer.selection = None;
        viewer.copy_feedback_until = 0.0;
    }
    let view = viewer
        .cached
        .get_or_insert_with(|| response::view(reply, viewer.mode));
    if copy {
        let text = if viewer.header_tab {
            reply
                .headers
                .iter()
                .map(|(key, value)| format!("{key}: {value}"))
                .collect::<Vec<_>>()
                .join("\n")
        } else {
            view.text.clone()
        };
        ui.ctx().copy_text(text);
        viewer.copy_feedback_until = now + 1.4;
        ui.ctx().request_repaint();
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(1400));
    }
    if ui.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::F)) {
        viewer.search.open = true;
        viewer.search.focus = true;
    }
    if viewer.search.open {
        search_bar(
            ui,
            &mut viewer.search,
            &reply.headers,
            view,
            viewer.header_tab,
        );
    }
    if !viewer.header_tab && !view.note.is_empty() {
        ui.label(theme::subdued(&view.note));
    }
    ui.separator();

    ui.push_id(
        ("response", request, viewer.header_tab, viewer.mode.label()),
        |ui| {
            if viewer.header_tab {
                let values: Vec<_> = reply
                    .headers
                    .iter()
                    .map(|(key, value)| vec![key.as_str(), value.as_str()])
                    .collect();
                table(ui, &["Header", "Value"], &values, &viewer.search, &mut save);
            } else {
                let search = &viewer.search;
                match &view.preview {
                    Preview::Text => text(ui, view, search, &mut viewer.selection, &mut save),
                    Preview::Table(data) => {
                        let headings: Vec<_> = data.columns.iter().map(String::as_str).collect();
                        let values: Vec<_> = data
                            .rows
                            .iter()
                            .map(|row| row.iter().map(String::as_str).collect())
                            .collect();
                        table(ui, &headings, &values, search, &mut save);
                    }
                    Preview::Xml(rows) => xml(ui, rows, search, &mut save),
                    Preview::Png(png) => {
                        let texture = viewer.texture.get_or_insert_with(|| {
                            ui.ctx().load_texture(
                                "response PNG",
                                egui::ColorImage::from_rgba_unmultiplied(png.size, &png.rgba),
                                Default::default(),
                            )
                        });
                        ScrollArea::both().show(ui, |ui| {
                            ui.add(
                                egui::Image::new(&*texture)
                                    .max_width(ui.available_width().max(120.0)),
                            );
                        });
                    }
                }
            }
        },
    );
    viewer.search.jump = false;
    save
}
