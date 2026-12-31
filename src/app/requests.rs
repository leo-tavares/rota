use std::sync::mpsc;

use eframe::egui::Context;
use rota::{
    request::{InputError, prepare},
    transport,
};

use crate::{dialogs::Dialog, editor::Tab};

use super::{App, Pending, RequestIssue};

impl App {
    pub(super) fn start(&mut self, context: &Context, id: String, with_auth: bool) {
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

    pub(super) fn cancel(&mut self) {
        if let Some(pending) = self.pending.take() {
            pending.task.abort();
            self.failed.insert(pending.id, RequestIssue::Canceled);
        }
    }

    pub(super) fn poll(&mut self) {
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
}
