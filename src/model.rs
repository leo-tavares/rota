mod collections;
mod environments;
mod proxy;
mod request;

use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

use collections::validate_nodes;
pub use collections::{Item, Kind, Node};
pub use environments::{Environment, Variable};
pub use proxy::{ProxyScheme, ProxySettings};
pub use request::{Auth, AuthMode, BodyKind, Pair, Request};

pub const INHERIT: &str = "inherit";
pub const NONE: &str = "none";
pub const MAX_DEPTH: usize = 80;

pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub struct State {
    pub version: u32,
    pub roots: Vec<Node>,
    pub environments: Vec<Environment>,
    pub default_env: String,
    #[serde(default)]
    pub selected: String,
    #[serde(default, skip_serializing_if = "HashMap::is_empty")]
    pub auth_origins: HashMap<String, Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy: Option<ProxySettings>,
}

impl State {
    pub fn empty() -> Self {
        Self {
            version: 1,
            roots: Vec::new(),
            environments: Vec::new(),
            default_env: NONE.into(),
            selected: String::new(),
            auth_origins: HashMap::new(),
            proxy: None,
        }
    }

    pub fn initial() -> Self {
        let environment = Environment {
            id: id(),
            name: "Local".into(),
            variables: vec![Variable {
                key: "base_url".into(),
                value: "http://localhost:8000".into(),
                secret: false,
            }],
        };
        let mut request = Node::new(Kind::Request, "Check status");
        request.request_mut().unwrap().url = "{{base_url}}/health".into();
        let mut collection = Node::new(Kind::Collection, "My collection");
        let selected = request.id.clone();
        collection.children_mut().unwrap().push(request);
        Self {
            roots: vec![collection],
            selected,
            default_env: environment.id.clone(),
            environments: vec![environment],
            ..Self::empty()
        }
    }
    pub fn validate(&self, fragment: bool) -> Result<(), String> {
        if self.version != 1 {
            return Err("Unsupported file version.".into());
        }
        let mut ids = HashSet::new();
        for environment in &self.environments {
            validate_id(&environment.id, &environment.name, &mut ids)?;
        }
        let environment_ids = ids.clone();
        if self.default_env != NONE && !environment_ids.contains(self.default_env.as_str()) {
            return Err("Default environment not found.".into());
        }
        validate_nodes(&self.roots, 0, fragment, &environment_ids, &mut ids)
    }
}

pub fn unique_name<'a>(base: &str, existing: impl Iterator<Item = &'a str>) -> String {
    let names: HashSet<_> = existing.map(str::to_lowercase).collect();
    let mut name = base.to_owned();
    let mut suffix = 2;
    while names.contains(&name.to_lowercase()) {
        name = format!("{base} ({suffix})");
        suffix += 1;
    }
    name
}

fn validate_id<'a>(id: &'a str, name: &str, ids: &mut HashSet<&'a str>) -> Result<(), String> {
    if name.trim().is_empty() || id.is_empty() {
        return Err("Invalid name or ID.".into());
    }
    if matches!(id, NONE | INHERIT) || !ids.insert(id) {
        return Err("Duplicate or reserved ID.".into());
    }
    Ok(())
}
