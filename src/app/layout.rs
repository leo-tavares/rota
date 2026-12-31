use eframe::egui::{
    self, CentralPanel, Context, Frame, Key, Margin, Modifiers, SidePanel, TopBottomPanel, Ui,
};
use rota::sharing::Selection;

use crate::{
    collections,
    dialogs::{self, Dialog},
    editor, theme, viewer,
};

use super::{App, RequestIssue, SAVE_DELAY};

impl App {
    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let toggle = theme::quiet_controls(ui, |ui| {
                ui.add(egui::Button::new("").min_size(egui::Vec2::splat(theme::CONTROL_HEIGHT)))
            });
            let label = if self.sidebar_hidden {
                "Show collections"
            } else {
                "Hide collections"
            };
            ui.ctx()
                .accesskit_node_builder(toggle.id, |node| node.set_label(label));
            let glyph = egui::Rect::from_center_size(toggle.rect.center(), egui::vec2(15.0, 12.0));
            let stroke = egui::Stroke::new(1.2_f32, theme::MUTED);
            ui.painter()
                .rect_stroke(glyph, 2, stroke, egui::StrokeKind::Inside);
            let rail = glyph.left() + 5.0;
            ui.painter().vline(rail, glyph.y_range(), stroke);
            if toggle.on_hover_text(format!("{label} (Ctrl+B)")).clicked() {
                self.sidebar_hidden = !self.sidebar_hidden;
            }

            let proxy_active = self
                .state()
                .proxy
                .as_ref()
                .is_some_and(|proxy| proxy.enabled);
            let path = self.state().path(&self.state().selected);
            let breadcrumb = std::iter::once("Workspace")
                .chain(
                    path.iter()
                        .filter(|node| node.request().is_none())
                        .map(|node| node.name.as_str()),
                )
                .collect::<Vec<_>>()
                .join("   /   ");
            let status = if self.save_failed {
                egui::RichText::new("Save failed").color(theme::ERROR)
            } else if self.dirty.is_some() {
                theme::subdued("Saving…")
            } else {
                theme::subdued("Saved locally")
            };
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui
                    .add(
                        egui::Button::new(if proxy_active {
                            "Proxy on"
                        } else {
                            "Proxy off"
                        })
                        .min_size(egui::vec2(94.0, theme::CONTROL_HEIGHT))
                        .selected(proxy_active),
                    )
                    .clicked()
                {
                    self.dialog = Some(Dialog::Proxy {
                        settings: Box::new(self.state().proxy.clone().unwrap_or_default()),
                        feedback: String::new(),
                    });
                }
                ui.label(status.size(12.0));
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(theme::subdued(&breadcrumb).size(12.0)).truncate())
                        .on_hover_text(breadcrumb);
                });
            });
        });
        if let Some((notice, error)) = &self.notice {
            let mut close = false;
            ui.horizontal(|ui| {
                ui.colored_label(if *error { theme::ERROR } else { theme::SUCCESS }, notice);
                close = ui.small_button("Dismiss").clicked();
            });
            if close {
                self.notice = None;
            }
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        theme::apply_sidebar(ui);
        ui.add_space(8.0);
        let brand = self.brand.get_or_insert_with(|| {
            let icon = theme::icon();
            ui.ctx().load_texture(
                "Rota icon",
                egui::ColorImage::from_rgba_unmultiplied(
                    [icon.width as usize, icon.height as usize],
                    &icon.rgba,
                ),
                Default::default(),
            )
        });
        ui.horizontal(|ui| {
            ui.add_space(4.0);
            ui.image((brand.id(), egui::Vec2::splat(32.0)));
            ui.label(theme::emphasis("Rota").size(30.0).color(theme::NAV_TEXT));
        });
        ui.add_space(18.0);
        TopBottomPanel::bottom("collection_tools")
            .show_separator_line(false)
            .frame(Frame::NONE)
            .exact_height(126.0)
            .show_inside(ui, |ui| self.sidebar_footer(ui));
        collections::show(ui, self);
    }

    fn sidebar_footer(&mut self, ui: &mut Ui) {
        ui.add_space(8.0);
        ui.separator();
        ui.horizontal(|ui| {
            ui.label(
                theme::emphasis("Default environment")
                    .size(12.0)
                    .color(theme::NAV_MUTED),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Manage").clicked() {
                    self.dialog = Some(Dialog::environments(self.state().default_env.clone()));
                }
            });
        });
        let mut default = self.state().default_env.clone();
        if editor::environment_combo(ui, "workspace_environment", &mut default, self.state()) {
            self.state_mut().default_env = default;
            self.changed();
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            let width = (ui.available_width() - theme::GAP) / 2.0;
            if ui
                .add_sized([width, theme::CONTROL_HEIGHT], egui::Button::new("Import"))
                .clicked()
            {
                self.import();
            }
            let selected = self.state().selected.clone();
            if ui
                .add_enabled(
                    !self.state().path(&selected).is_empty(),
                    egui::Button::new("Export").min_size(egui::vec2(width, theme::CONTROL_HEIGHT)),
                )
                .clicked()
            {
                self.export(Selection::Item(selected));
            }
        });
    }

    fn request_editor(&mut self, ui: &mut Ui, context: &Context, id: &str) {
        let path = self.state().path(id);
        let Some(node) = path.last() else {
            ui.heading("Collections");
            ui.label(theme::subdued(
                "Select a request or create a collection to get started.",
            ));
            return;
        };
        let title = node.name.clone();
        let environment = self
            .state()
            .environment(self.state().active_env(&path))
            .map_or("No environment", |env| &env.name)
            .to_owned();
        ui.horizontal(|ui| {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                collections::editor_options(ui, self, id, &environment);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.add(egui::Label::new(theme::emphasis(&title).size(27.0)).truncate())
                        .on_hover_text(title);
                });
            });
        });
        ui.add_space(6.0);
        let App {
            workspace,
            editor,
            pending,
            ..
        } = self;
        let busy = pending.as_ref().map(|job| job.id.as_str());
        let result = editor::show(ui, &mut workspace.state, id, editor, busy);
        if result.changed {
            self.changed();
        }
        match result.command {
            Some(editor::Command::Send) => self.start(context, id.into(), true),
            Some(editor::Command::Cancel) => self.cancel(),
            Some(editor::Command::EditVariable(variable)) => self.variable(id, "", variable, true),
            Some(editor::Command::Bulk(kind)) => {
                self.dialog = Some(Dialog::Bulk {
                    id: id.into(),
                    kind,
                    text: String::new(),
                    feedback: String::new(),
                })
            }
            Some(editor::Command::ManageEnvironment(environment)) => {
                self.dialog = Some(Dialog::environments(environment))
            }
            None => {}
        }
    }

    fn response(&mut self, ui: &mut Ui, id: &str) {
        let sending = self.pending.as_ref().is_some_and(|job| job.id == id);
        if sending {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Sending request…");
            });
        }
        let issue = self.failed.get(id);
        if !self.replies.contains_key(id) {
            ui.label(theme::emphasis("Response").size(17.0));
        }
        match issue {
            Some(RequestIssue::Canceled) => {
                ui.label(theme::subdued("Request canceled."));
            }
            Some(RequestIssue::Error(message)) if self.editor.missing.is_none() => {
                ui.colored_label(theme::ERROR, message);
            }
            _ => {}
        }
        if let Some(reply) = self.replies.get(id) {
            if sending || issue.is_some() {
                ui.label(theme::subdued("Previous response"));
            }
            if let Some(selection) = viewer::show(ui, &mut self.viewer, reply, id) {
                self.variable(id, &selection.value, selection.name, false);
            }
        } else if !sending && issue.is_none() {
            Frame::new().fill(theme::PANEL).show(ui, |ui| {
                let available = ui.available_size();
                ui.allocate_ui_with_layout(
                    available,
                    egui::Layout::top_down(egui::Align::Center),
                    |ui| {
                        ui.set_min_size(available);
                        ui.add_space((available.y - 46.0).max(0.0) / 2.0);
                        ui.label(theme::subdued("Send the request to see the response."));
                        ui.label(theme::subdued("Ctrl + Enter").monospace().size(12.0));
                    },
                );
            });
        }
    }

    pub(super) fn render(&mut self, context: &Context) {
        self.poll();
        if let Some(dirty) = self.dirty.filter(|_| !self.save_failed) {
            if dirty.elapsed() >= SAVE_DELAY {
                self.save();
            } else {
                context.request_repaint_after(SAVE_DELAY.saturating_sub(dirty.elapsed()));
            }
        }
        if context.input(|input| input.viewport().close_requested()) && !self.save() {
            context.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if self.dialog.is_none() && context.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::B)) {
            self.sidebar_hidden = !self.sidebar_hidden;
        }
        if !self.sidebar_hidden {
            SidePanel::left("collections")
                .frame(
                    Frame::new()
                        .fill(theme::SIDEBAR)
                        .inner_margin(Margin::same(14)),
                )
                .show_separator_line(false)
                .default_width(245.0)
                .min_width(208.0)
                .max_width((context.screen_rect().width() - 530.0).clamp(208.0, 380.0))
                .show(context, |ui| self.sidebar(ui));
        }
        TopBottomPanel::top("toolbar")
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(theme::SURFACE)
                    .inner_margin(Margin::symmetric(14, 7)),
            )
            .show(context, |ui| self.toolbar(ui));
        if let Some(job) = &self.pending
            && job.id != self.state().selected
        {
            let title = self
                .state()
                .path(&job.id)
                .last()
                .map_or("request", |node| &node.name);
            let cancel = TopBottomPanel::top("in_flight")
                .show(context, |ui| {
                    ui.horizontal(|ui| {
                        let cancel = ui.button("Cancel").clicked();
                        ui.add(egui::Label::new(format!("Sending {title}…")).truncate());
                        cancel
                    })
                    .inner
                })
                .inner;
            if cancel {
                self.cancel();
            }
        }
        let selected = self.state().selected.clone();
        let is_request = self
            .state()
            .path(&selected)
            .last()
            .is_some_and(|node| node.request().is_some());
        let card = Frame::new()
            .fill(theme::SURFACE)
            .inner_margin(Margin::same(theme::INSET));
        CentralPanel::default()
            .frame(
                Frame::new()
                    .fill(theme::PANEL)
                    .inner_margin(Margin::same(14)),
            )
            .show(context, |ui| {
                if is_request {
                    let panel = TopBottomPanel::top("request")
                        .frame(card)
                        .resizable(true)
                        .show_separator_line(false)
                        .default_height((ui.available_height() * 0.53).max(308.0))
                        .min_height(220.0)
                        .max_height((ui.available_height() - 190.0).max(220.0))
                        .show_inside(ui, |ui| self.request_editor(ui, context, &selected));
                    ui.add_space(8.0);
                    let center = panel.response.rect.center_bottom() + egui::vec2(0.0, 2.0);
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(center, egui::vec2(30.0, 2.0)),
                        1,
                        egui::Color32::from_rgb(180, 193, 201),
                    );
                    CentralPanel::default()
                        .frame(card)
                        .show_inside(ui, |ui| self.response(ui, &selected));
                } else {
                    CentralPanel::default()
                        .frame(card)
                        .show_inside(ui, |ui| self.request_editor(ui, context, &selected));
                }
            });
        if self.dialog.is_none()
            && is_request
            && context.input_mut(|input| input.consume_key(Modifiers::CTRL, Key::Enter))
        {
            self.start(context, selected, true);
        }
        if let Some(mut dialog) = self.dialog.take() {
            let result = dialogs::show(context, &mut dialog, &mut self.workspace.state);
            if result.changed {
                self.changed();
            }
            if result.keep {
                self.dialog = Some(dialog);
            }
            if let Some(action) = result.action {
                self.action(context, action);
            }
        }
        theme::draw_focus(context);
    }
}
