mod layout;
mod requests;
mod sharing;
mod variables;

use std::{
    collections::{HashMap, HashSet},
    sync::mpsc,
    time::{Duration, Instant},
};

use eframe::egui::{self, Context};
use rota::{
    model::State,
    sharing::Selection,
    transport::{self, Reply},
    workspace::Workspace,
};
use tokio::{runtime::Runtime, task::JoinHandle};

use crate::{
    dialogs::{Action, Dialog},
    editor::Editor,
    viewer::Viewer,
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
    brand: Option<egui::TextureHandle>,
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
            brand: None,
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

#[cfg(test)]
mod tests;
