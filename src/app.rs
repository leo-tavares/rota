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
    failed: HashMap<String, String>,
    pub editor: Editor,
    pub viewer: Viewer,
    pub dialog: Option<Dialog>,
    pub open_folders: HashSet<String>,
    pub filter: String,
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
                self.failed.insert(id, message);
                return;
            }
        };
        self.editor.missing = None;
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
            self.failed.insert(pending.id, "Request canceled.".into());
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
                self.failed.insert(id, error);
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
            ui.heading("Rota");
            ui.separator();
            if ui.button("Import…").clicked() {
                self.import();
            }
            if ui.button("Environments").clicked() {
                let selected = self.state().default_env.clone();
                self.dialog = Some(Dialog::environments(selected));
            }
            let proxy_active = self
                .state()
                .proxy
                .as_ref()
                .is_some_and(|proxy| proxy.enabled);
            if ui
                .button(if proxy_active { "Proxy on" } else { "Proxy" })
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
                ui.label(theme::subdued("Active environment"));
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
        let busy = pending.is_some();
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
        if let Some(error) = self.failed.get(id) {
            ui.colored_label(theme::ERROR, error);
        }
        if let Some(reply) = self.replies.get(id) {
            if let Some(selection) = viewer::show(ui, &mut self.viewer, reply, id) {
                self.variable(id, &selection.value, selection.name, false);
            }
        } else if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.id == id)
        {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label("Sending request…");
            });
        } else {
            ui.label(theme::subdued("Send this request to see the response."));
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
        TopBottomPanel::top("toolbar")
            .frame(Frame::central_panel(&context.style()).inner_margin(Margin::symmetric(16, 9)))
            .show(context, |ui| self.toolbar(ui));
        SidePanel::left("collections")
            .default_width(245.0)
            .min_width(190.0)
            .max_width(380.0)
            .show(context, |ui| collections::show(ui, self));
        let selected = self.state().selected.clone();
        let is_request = self
            .state()
            .path(&selected)
            .last()
            .is_some_and(|node| node.request().is_some());
        CentralPanel::default().show(context, |ui| {
            if is_request {
                TopBottomPanel::top("request")
                    .resizable(true)
                    .default_height(260.0)
                    .min_height(200.0)
                    .max_height((ui.available_height() - 160.0).max(200.0))
                    .show_inside(ui, |ui| self.request_editor(ui, context, &selected));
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
    }
}
