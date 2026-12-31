use rota::{
    model::{Environment, Variable, id, unique_name},
    sharing,
};

use crate::dialogs::{Dialog, VariableDraft};

use super::App;

impl App {
    pub(super) fn variable(&mut self, id: &str, value: &str, key: String, edit: bool) {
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

    pub(super) fn save_variable(&mut self, mut draft: VariableDraft) {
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
}
