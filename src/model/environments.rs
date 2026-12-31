use serde::{Deserialize, Serialize};

use super::{AuthMode, INHERIT, NONE, Node, State};

#[derive(Deserialize, Serialize, Clone, Default, PartialEq, Eq)]
pub struct Variable {
    pub key: String,
    pub value: String,
    pub secret: bool,
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub struct Environment {
    pub id: String,
    pub name: String,
    pub variables: Vec<Variable>,
}

impl State {
    pub fn environment(&self, id: &str) -> Option<&Environment> {
        self.environments
            .iter()
            .find(|environment| environment.id == id)
    }

    pub fn active_env<'a>(&'a self, path: &[&'a Node]) -> &'a str {
        path.iter()
            .rev()
            .find(|node| node.env != INHERIT)
            .map_or(&self.default_env, |node| &node.env)
    }

    pub fn auth_source<'a>(path: &[&'a Node]) -> Option<&'a Node> {
        path.iter()
            .rev()
            .copied()
            .find(|node| node.auth.mode != AuthMode::Inherit)
    }

    pub fn delete_environment(&mut self, id: &str) {
        self.environments.retain(|env| env.id != id);
        if self.default_env == id {
            self.default_env = NONE.into();
        }
        for root in &mut self.roots {
            root.visit_mut(&mut |node| {
                if node.env == id {
                    node.env = INHERIT.into();
                }
            });
        }
    }
}
