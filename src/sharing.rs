mod redaction;

use std::collections::{BTreeSet, HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{
    model::{Auth, AuthMode, Environment, INHERIT, Kind, NONE, Node, State, id, unique_name},
    workspace::{Error, parse},
};

use redaction::redact;
pub use redaction::sensitive_name;

pub const FORMAT: &str = "relay-http";

#[derive(Deserialize, Serialize, Clone)]
pub struct Package {
    format: String,
    version: u32,
    pub roots: Vec<Node>,
    pub environments: Vec<Environment>,
    default_env: String,
}

#[derive(Clone)]
pub enum Selection {
    Item(String),
    Environment(String),
}

pub fn export(
    state: &State,
    selection: &Selection,
    include: bool,
) -> Result<(Package, BTreeSet<String>), Error> {
    let (roots, environments) = match selection {
        Selection::Environment(id) => {
            let environment = state
                .environment(id)
                .ok_or_else(|| invalid("Select an environment to export."))?;
            (Vec::new(), vec![environment.clone()])
        }
        Selection::Item(id) => {
            let path = state.path(id);
            let mut item = (*path
                .last()
                .ok_or_else(|| invalid("Select an item to export."))?)
            .clone();
            if item.env == INHERIT {
                item.env = state.active_env(&path).into();
            }
            if item.auth.mode == AuthMode::Inherit {
                item.auth = State::auth_source(&path).map_or(
                    Auth {
                        mode: AuthMode::None,
                        ..Auth::default()
                    },
                    |source| source.auth.clone(),
                );
            }
            let mut used = HashSet::new();
            item.visit_mut(&mut |node| {
                used.insert(node.env.clone());
                if let Some(request) = node.request_mut() {
                    request.file.clear();
                }
            });
            (
                vec![item],
                state
                    .environments
                    .iter()
                    .filter(|env| used.contains(&env.id))
                    .cloned()
                    .collect(),
            )
        }
    };
    let mut package = Package {
        format: FORMAT.into(),
        version: 1,
        roots,
        environments,
        default_env: NONE.into(),
    };
    let omitted = if include {
        BTreeSet::new()
    } else {
        redact(&mut package)
    };
    Ok((package, omitted))
}

impl Package {
    pub fn decode(data: &[u8]) -> Result<Self, Error> {
        let package: Self = parse(data)?;
        package.validate()?;
        Ok(package)
    }

    pub fn preview(&self) -> Result<String, Error> {
        Ok(serde_json::to_string_pretty(self)?)
    }

    fn validate(&self) -> Result<(), Error> {
        if self.format != FORMAT {
            return Err(invalid("Select a JSON file exported from Rota."));
        }
        State {
            version: self.version,
            roots: self.roots.clone(),
            environments: self.environments.clone(),
            default_env: self.default_env.clone(),
            ..State::empty()
        }
        .validate(true)
        .map_err(invalid)
    }
}

pub fn import(
    state: &mut State,
    mut package: Package,
    destination: Option<&str>,
) -> Result<(usize, usize), Error> {
    package.validate()?;
    let count = (package.roots.len(), package.environments.len());
    if count == (0, 0) {
        return Err(invalid("The file is empty."));
    }
    let mut merged = state.clone();
    let mut mapped = HashMap::new();
    for mut env in package.environments {
        let new_id = id();
        mapped.insert(env.id, new_id.clone());
        env.id = new_id;
        env.name = unique_name(
            &env.name,
            merged.environments.iter().map(|env| env.name.as_str()),
        );
        merged.environments.push(env);
    }
    let mut parent = destination.and_then(|id| {
        merged
            .path(id)
            .into_iter()
            .rev()
            .find(|node| node.kind() != Kind::Request)
            .map(|node| node.id.clone())
    });
    for mut node in package.roots.drain(..) {
        node.visit_mut(&mut |item| {
            item.id = id();
            if let Some(new_id) = mapped.get(&item.env) {
                item.env.clone_from(new_id);
            }
            if let Some(request) = item.request_mut() {
                request.file.clear();
            }
        });
        if node.kind() != Kind::Collection && parent.is_none() {
            parent = Some(
                merged
                    .insert(Node::new(Kind::Collection, "Imported"), None)
                    .map_err(invalid)?,
            );
        }
        let target = if node.kind() == Kind::Collection {
            None
        } else {
            parent.as_deref()
        };
        merged.selected = merged.insert(node, target).map_err(invalid)?;
    }
    merged.validate(false).map_err(invalid)?;
    *state = merged;
    Ok(count)
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
