use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::{Duration, Instant},
};

use eframe::egui::{
    self, CentralPanel, Context, Frame, Key, Margin, Modifiers, SidePanel, TopBottomPanel, Ui,
};
use rota::{
    model::{Environment, State, Variable, id, unique_name},
    request::{InputError, prepare},
    sharing::{self, Selection},
    transport::{self, Reply},
    workspace::Workspace,
};
use tokio::{runtime::Runtime, task::JoinHandle};

use crate::{
    collections,
    dialogs::{self, Action, Dialog, VariableDraft},
    editor::{self, Editor, Tab},
    theme,
    viewer::{self, Viewer},
};

const SAVE_DELAY: Duration = Duration::from_millis(400);

enum RequestIssue {
    Canceled,
    Error(String),
}

struct Pending {
    id: String,
    task: JoinHandle<()>,
    finished: mpsc::Receiver<Result<Reply, transport::Error>>,
}

pub struct App {
    workspace: Workspace,
    runtime: Runtime,
    pending: Option<Pending>,
    replies: HashMap<String, Reply>,
    failed: HashMap<String, RequestIssue>,
    pub editor: Editor,
    pub viewer: Viewer,
    pub dialog: Option<Dialog>,
    pub open_folders: HashSet<String>,
    pub filter: String,
    sidebar_hidden: bool,
    pub notice: Option<(String, bool)>,
    dirty: Option<Instant>,
    save_failed: bool,
}

impl App {
    pub fn new(workspace: Workspace) -> std::io::Result<Self> {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?;
        let mut app = Self {
            workspace,
            runtime,
            pending: None,
            replies: HashMap::new(),
            failed: HashMap::new(),
            editor: Editor::default(),
            viewer: Viewer::default(),
            dialog: None,
            open_folders: HashSet::new(),
            filter: String::new(),
            sidebar_hidden: false,
            notice: None,
            dirty: None,
            save_failed: false,
        };
        let selection = app.state().selected.clone();
        app.reveal(&selection);
        Ok(app)
    }

    pub fn state(&self) -> &State {
        &self.workspace.state
    }
    pub fn state_mut(&mut self) -> &mut State {
        &mut self.workspace.state
    }

    pub fn changed(&mut self) {
        self.dirty = Some(Instant::now());
        self.save_failed = false;
    }

    pub fn notify(&mut self, text: impl Into<String>, error: bool) {
        self.notice = Some((text.into(), error));
    }

    pub fn select(&mut self, id: String) {
        if self.state().selected == id {
            return;
        }
        self.state_mut().selected.clone_from(&id);
        self.reveal(&id);
        self.editor = Editor::default();
        self.viewer.reset();
        self.changed();
    }

    pub fn reveal(&mut self, id: &str) {
        let folders: Vec<_> = self
            .state()
            .path(id)
            .iter()
            .map(|item| item.id.clone())
            .collect();
        self.open_folders.extend(folders);
    }

    fn save(&mut self) -> bool {
        if self.dirty.is_none() {
            return true;
        }
        match self.workspace.save() {
            Ok(()) => {
                self.dirty = None;
                self.save_failed = false;
                true
            }
            Err(error) => {
                self.save_failed = true;
                self.notify(format!("Could not save the workspace. {error}"), true);
                false
            }
        }
    }

    fn start(&mut self, context: &Context, id: String, with_auth: bool) {
        if self.pending.is_some() {
            return;
        }
        self.editor.missing = None;
        let request = match prepare(self.state(), &id, with_auth) {
            Ok(request) => request,
            Err(InputError::Approval(approval)) => {
                self.dialog = Some(Dialog::Approval { id, approval });
                return;
            }
            Err(error) => {
                let message = error.to_string();
                match error {
                    InputError::Expansion(rota::request::ExpansionError::Missing {
                        key, ..
                    }) => self.editor.missing = Some(key),
                    InputError::Json { position, .. } => {
                        self.editor.tab = Tab::Body;
                        self.editor.json_cursor = Some(position);
                    }
                    _ => {}
                }
                self.failed.insert(id, RequestIssue::Error(message));
                return;
            }
        };
        self.failed.remove(&id);
        let (sender, finished) = mpsc::channel();
        let context = context.clone();
        let task = self.runtime.spawn(async move {
            let result = transport::send(request).await;
            let _ = sender.send(result);
            context.request_repaint();
        });
        self.pending = Some(Pending { id, task, finished });
    }

    fn cancel(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.task.abort();
            self.failed.insert(pending.id, RequestIssue::Canceled);
        }
    }

    fn poll(&mut self) {
        let Some(pending) = &self.pending else {
            return;
        };
        let result = match pending.finished.try_recv() {
            Ok(result) => result.map_err(|error| error.to_string()),
            Err(mpsc::TryRecvError::Empty) => return,
            Err(mpsc::TryRecvError::Disconnected) => {
                Err("The request worker stopped unexpectedly.".into())
            }
        };
        let id = self.pending.take().unwrap().id;
        if self.state().path(&id).is_empty() {
            return;
        }
        match result {
            Ok(reply) => {
                self.replies.insert(id.clone(), reply);
                if self.state().selected == id {
                    self.viewer.reset();
                }
            }
            Err(error) => {
                self.failed.insert(id, RequestIssue::Error(error));
            }
        }
    }

    pub fn delete_response(&mut self, id: &str) {
        self.replies.remove(id);
        self.failed.remove(id);
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == id)
        {
            self.cancel();
            self.failed.remove(id);
        }
    }

    fn import(&mut self) {
        let Some(file) = rfd::FileDialog::new()
            .set_title("Import collection or environment")
            .add_filter("JSON files", &["json"])
            .pick_file()
        else {
            return;
        };
        let data = std::fs::read(file).map_err(rota::workspace::Error::from);
        let selected = self.state().selected.clone();
        match data
            .and_then(|data| sharing::Package::decode(&data))
            .and_then(|package| sharing::import(self.state_mut(), package, Some(&selected)))
        {
            Ok((items, environments)) => {
                let selected = self.state().selected.clone();
                self.reveal(&selected);
                self.editor = Editor::default();
                self.viewer.reset();
                self.changed();
                self.notify(
                    format!("Imported {items} item(s) and {environments} environment(s)."),
                    false,
                );
            }
            Err(error) => self.notify(format!("Import failed. {error}"), true),
        }
    }

    pub fn export(&mut self, selection: Selection) {
        match dialogs::ExportDraft::new(self.state(), selection) {
            Ok(draft) => self.dialog = Some(Dialog::Export(Box::new(draft))),
            Err(error) => self.notify(format!("Export failed. {error}"), true),
        }
    }

    fn toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.heading(egui::RichText::new("Rota").strong().color(theme::ACCENT));
            if theme::quiet_controls(ui, |ui| {
                ui.selectable_label(!self.sidebar_hidden, "Collections")
            })
            .on_hover_text("Toggle collections (Ctrl+B)")
            .clicked()
            {
                self.sidebar_hidden = !self.sidebar_hidden;
            }
            ui.separator();
            let (import, environments) = theme::quiet_controls(ui, |ui| {
                (
                    ui.button("Import…").clicked(),
                    ui.button("Environments").clicked(),
                )
            });
            if import {
                self.import();
            }
            if environments {
                let selected = self.state().default_env.clone();
                self.dialog = Some(Dialog::environments(selected));
            }
            let proxy_active = self
                .state()
                .proxy
                .as_ref()
                .is_some_and(|proxy| proxy.enabled);
            if theme::quiet_controls(ui, |ui| {
                ui.selectable_label(
                    proxy_active,
                    if proxy_active { "Proxy on" } else { "Proxy" },
                )
            })
            .clicked()
            {
                self.dialog = Some(Dialog::Proxy {
                    settings: Box::new(self.state().proxy.clone().unwrap_or_default()),
                    feedback: String::new(),
                });
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut default = self.state().default_env.clone();
                if editor::environment_combo(
                    ui,
                    "workspace_environment",
                    &mut default,
                    self.state(),
                    false,
                ) {
                    self.state_mut().default_env = default;
                    self.changed();
                }
                ui.label(theme::subdued("Workspace default"));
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

    fn request_editor(&mut self, ui: &mut Ui, context: &Context, id: &str) {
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
            ui.label(theme::subdued("Press Ctrl+Enter to send this request."));
        }
    }

    fn variable(&mut self, id: &str, value: &str, key: String, edit: bool) {
        let path = self.state().path(id);
        let active = self.state().environment(self.state().active_env(&path));
        let mut draft = VariableDraft {
            request: id.into(),
            environment: active.map(|env| env.id.clone()),
            destination: active.map(|env| env.name.clone()).unwrap_or_else(|| {
                format!(
                    "{} environment",
                    path.last().map_or("Request", |node| &node.name)
                )
            }),
            secret: sharing::sensitive_name(&key)
                || (!edit && !value.bytes().all(|byte| byte.is_ascii_digit())),
            key,
            value: value.into(),
            edit,
            confirm: false,
            feedback: String::new(),
        };
        if let Some(row) =
            active.and_then(|env| env.variables.iter().find(|row| row.key.trim() == draft.key))
        {
            if edit {
                draft.value.clone_from(&row.value);
            }
            draft.secret |= row.secret;
        }
        self.dialog = Some(Dialog::Variable(draft));
    }

    fn save_variable(&mut self, mut draft: VariableDraft) {
        let name = draft.key.trim();
        if name.is_empty() || name.contains(['{', '}', '\r', '\n']) {
            draft.feedback = "Enter a name without braces or line breaks.".into();
            self.dialog = Some(Dialog::Variable(draft));
            return;
        }
        if self.state().path(&draft.request).is_empty() {
            return;
        }
        let replacement = self
            .state()
            .environment(draft.environment.as_deref().unwrap_or(""))
            .and_then(|env| env.variables.iter().find(|row| row.key.trim() == name))
            .is_some_and(|row| !row.value.is_empty() && row.value != draft.value);
        if replacement && !draft.confirm {
            draft.confirm = true;
            draft.feedback = format!("Replace “{name}” in “{}”?", draft.destination);
            self.dialog = Some(Dialog::Variable(draft));
            return;
        }
        let workspace = self.state_mut();
        let env_id = draft.environment.unwrap_or_else(|| {
            let environment = Environment {
                id: id(),
                name: unique_name(
                    &draft.destination,
                    workspace.environments.iter().map(|env| env.name.as_str()),
                ),
                variables: Vec::new(),
            };
            let env_id = environment.id.clone();
            workspace.environments.push(environment);
            if let Some(node) = workspace.node_mut(&draft.request) {
                node.env.clone_from(&env_id);
            }
            env_id
        });
        if let Some(env) = workspace
            .environments
            .iter_mut()
            .find(|env| env.id == env_id)
        {
            let row = Variable {
                key: name.into(),
                value: draft.value,
                secret: draft.secret,
            };
            if let Some(previous) = env.variables.iter_mut().find(|row| row.key.trim() == name) {
                *previous = row;
            } else {
                env.variables.push(row);
            }
            self.editor.missing = None;
            self.failed.remove(&draft.request);
            self.changed();
        }
    }

    fn action(&mut self, context: &Context, action: Action) {
        match action {
            Action::Send {
                id,
                approval,
                with_auth,
            } => {
                if let Some(approval) = approval {
                    approval.allow(self.state_mut());
                    self.changed();
                }
                self.start(context, id, with_auth);
            }
            Action::Variable(draft) => self.save_variable(draft),
            Action::Select(id) => {
                self.select(id.clone());
                self.reveal(&id);
            }
            Action::Removed(ids) => {
                for id in ids {
                    self.delete_response(&id);
                }
                self.viewer.reset();
            }
            Action::ExportEnvironment(id) => self.export(Selection::Environment(id)),
            Action::Notify(message, error) => self.notify(message, error),
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, context: &Context, _frame: &mut eframe::Frame) {
        self.render(context);
    }
}

impl App {
    fn render(&mut self, context: &Context) {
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
        TopBottomPanel::top("toolbar")
            .frame(
                Frame::central_panel(&context.style())
                    .fill(theme::PANEL)
                    .inner_margin(Margin::symmetric(theme::INSET, 8)),
            )
            .show(context, |ui| self.toolbar(ui));
        if !self.sidebar_hidden {
            SidePanel::left("collections")
                .frame(
                    Frame::new()
                        .fill(theme::SIDEBAR)
                        .inner_margin(Margin::symmetric(12, 12)),
                )
                .default_width(258.0)
                .min_width(210.0)
                .max_width((context.screen_rect().width() - 490.0).clamp(210.0, 380.0))
                .show(context, |ui| collections::show(ui, self));
        }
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
        CentralPanel::default().show(context, |ui| {
            if is_request {
                let panel = TopBottomPanel::top("request")
                    .resizable(true)
                    .default_height(310.0)
                    .min_height(215.0)
                    .max_height((ui.available_height() - 190.0).max(215.0))
                    .show_inside(ui, |ui| self.request_editor(ui, context, &selected));
                let center = panel.response.rect.center_bottom();
                ui.painter().line_segment(
                    [
                        center - egui::vec2(18.0, 0.0),
                        center + egui::vec2(18.0, 0.0),
                    ],
                    egui::Stroke::new(3.0_f32, theme::MUTED),
                );
                CentralPanel::default().show_inside(ui, |ui| self.response(ui, &selected));
            } else {
                self.request_editor(ui, context, &selected);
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

#[cfg(test)]
mod tests {
    use super::*;
    use egui::accesskit::Role;

    #[test]
    fn primary_controls_and_selection_are_accessible_across_window_sizes() {
        let directory = tempfile::tempdir().unwrap();
        let mut app = App::new(Workspace::open(directory.path()).unwrap()).unwrap();
        let package = sharing::Package::decode(include_bytes!(
            "../outputs/examples/dummyjson/dummyjson.rota.json"
        ))
        .unwrap();
        sharing::import(app.state_mut(), package, None).unwrap();
        let selected = app.state().roots[1].children()[0].children()[0].id.clone();
        app.select(selected.clone());
        app.replies.insert(
            selected,
            Reply {
                status: 200,
                reason: "OK".into(),
                data: br#"{"products":[]}"#.to_vec(),
                elapsed: Duration::from_millis(40),
                truncated: false,
                headers: Vec::new(),
            },
        );

        for size in [egui::vec2(800.0, 600.0), egui::vec2(1240.0, 820.0)] {
            for scale in [1.0, 1.25, 1.5] {
                let ctx = Context::default();
                theme::apply(&ctx);
                ctx.enable_accesskit();
                let mut input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                };
                input
                    .viewports
                    .get_mut(&egui::ViewportId::ROOT)
                    .unwrap()
                    .native_pixels_per_point = Some(scale);
                let _ = ctx.run(input.clone(), |ctx| app.render(ctx));
                let output = ctx.run(input, |ctx| app.render(ctx));
                let tree = output.platform_output.accesskit_update.unwrap();
                let nodes = tree.nodes.iter().map(|(_, node)| node);
                assert!(nodes.clone().any(|node| node.role() == Role::TreeItem
                    && node.label() == Some("List products")
                    && node.is_selected() == Some(true)));
                for heading in ["Name", "Value"] {
                    let header = nodes
                        .clone()
                        .find(|node| node.role() == Role::Label && node.value() == Some(heading))
                        .unwrap();
                    let row_label = format!("{heading}, row 1");
                    let first_field = nodes
                        .clone()
                        .find(|node| node.label() == Some(row_label.as_str()))
                        .unwrap();
                    let inset = header.bounds().unwrap().x0 - first_field.bounds().unwrap().x0;
                    assert!(
                        (inset - 8.0).abs() < 1.0,
                        "Misaligned {heading} column at {size:?} @ {scale}: {inset}"
                    );
                }
                for label in [
                    "Send",
                    "Params",
                    "Environment",
                    "Search",
                    "Copy",
                    "Bulk paste…",
                    "Name",
                    "Value",
                ] {
                    let control = nodes
                        .clone()
                        .find(|node| {
                            node.label() == Some(label)
                                || node.role() == Role::Label && node.value() == Some(label)
                        })
                        .unwrap_or_else(|| panic!("Missing {label}"));
                    let bounds = control.bounds().unwrap();
                    assert!(
                        bounds.x0 >= 0.0
                            && bounds.y0 >= 0.0
                            && bounds.x1 <= f64::from(size.x * scale)
                            && bounds.y1 <= f64::from(size.y * scale),
                        "{label} outside {size:?} @ {scale}: {bounds:?}"
                    );
                }
            }
        }
    }
}
