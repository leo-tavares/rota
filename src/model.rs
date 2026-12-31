use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const INHERIT: &str = "inherit";
pub const NONE: &str = "none";
pub const MAX_DEPTH: usize = 80;

pub fn id() -> String {
    Uuid::new_v4().simple().to_string()
}

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Pair {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

impl Pair {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled: true,
        }
    }
}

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

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    #[default]
    Inherit,
    None,
    Bearer,
    Basic,
}

impl AuthMode {
    pub const ALL: [Self; 4] = [Self::Inherit, Self::None, Self::Bearer, Self::Basic];
    pub fn label(self) -> &'static str {
        match self {
            Self::Inherit => "Inherit from parent",
            Self::None => "No Auth",
            Self::Bearer => "Bearer Token",
            Self::Basic => "Basic Auth",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Default, PartialEq, Eq)]
pub struct Auth {
    pub mode: AuthMode,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
}

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BodyKind {
    #[default]
    None,
    Json,
    Text,
    Form,
    File,
}

impl BodyKind {
    pub const ALL: [Self; 5] = [Self::None, Self::Json, Self::Text, Self::Form, Self::File];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Json => "JSON",
            Self::Text => "Text",
            Self::Form => "Form URL Encoded",
            Self::File => "File",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub params: Vec<Pair>,
    pub headers: Vec<Pair>,
    pub body_kind: BodyKind,
    pub body: String,
    pub form: Vec<Pair>,
    pub file: String,
    pub target: String,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            method: "GET".into(),
            url: String::new(),
            params: Vec::new(),
            headers: Vec::new(),
            body_kind: BodyKind::None,
            body: String::new(),
            form: Vec::new(),
            file: String::new(),
            target: String::new(),
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Collection,
    Folder,
    Request,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Collection => "Collection",
            Self::Folder => "Folder",
            Self::Request => "Request",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Item {
    Collection { children: Vec<Node> },
    Folder { children: Vec<Node> },
    Request(Box<Request>),
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub struct Node {
    pub id: String,
    pub name: String,
    pub env: String,
    pub auth: Auth,
    #[serde(flatten)]
    pub item: Item,
}

impl Node {
    pub fn new(kind: Kind, name: impl Into<String>) -> Self {
        let item = match kind {
            Kind::Collection => Item::Collection {
                children: Vec::new(),
            },
            Kind::Folder => Item::Folder {
                children: Vec::new(),
            },
            Kind::Request => Item::Request(Box::default()),
        };
        Self {
            id: id(),
            name: name.into(),
            env: INHERIT.into(),
            auth: Auth::default(),
            item,
        }
    }

    pub fn kind(&self) -> Kind {
        match &self.item {
            Item::Collection { .. } => Kind::Collection,
            Item::Folder { .. } => Kind::Folder,
            Item::Request(_) => Kind::Request,
        }
    }

    pub fn children(&self) -> &[Self] {
        match &self.item {
            Item::Collection { children } | Item::Folder { children } => children,
            Item::Request(_) => &[],
        }
    }

    pub fn children_mut(&mut self) -> Option<&mut Vec<Self>> {
        match &mut self.item {
            Item::Collection { children } | Item::Folder { children } => Some(children),
            Item::Request(_) => None,
        }
    }

    pub fn request(&self) -> Option<&Request> {
        match &self.item {
            Item::Request(request) => Some(request),
            _ => None,
        }
    }

    pub fn request_mut(&mut self) -> Option<&mut Request> {
        match &mut self.item {
            Item::Request(request) => Some(request),
            _ => None,
        }
    }

    pub fn visit_mut(&mut self, visit: &mut impl FnMut(&mut Self)) {
        visit(self);
        if let Some(children) = self.children_mut() {
            for node in children {
                node.visit_mut(visit);
            }
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProxyScheme {
    #[default]
    Http,
    Https,
}

impl ProxyScheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Http => "HTTP",
            Self::Https => "HTTPS",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct ProxySettings {
    pub enabled: bool,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: String,
    pub authenticate: bool,
    pub username: String,
    pub password: String,
    pub bypass: String,
    pub allow_plain_auth: bool,
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            scheme: ProxyScheme::Http,
            host: String::new(),
            port: "8080".into(),
            authenticate: false,
            username: String::new(),
            password: String::new(),
            bypass: String::new(),
            allow_plain_auth: false,
        }
    }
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

    pub fn path(&self, id: &str) -> Vec<&Node> {
        fn find<'a>(items: &'a [Node], id: &str, path: &mut Vec<&'a Node>) -> bool {
            for item in items {
                path.push(item);
                if item.id == id || find(item.children(), id, path) {
                    return true;
                }
                path.pop();
            }
            false
        }
        let mut path = Vec::new();
        find(&self.roots, id, &mut path);
        path
    }

    pub fn node_mut(&mut self, id: &str) -> Option<&mut Node> {
        fn find<'a>(items: &'a mut [Node], id: &str) -> Option<&'a mut Node> {
            for item in items {
                if item.id == id {
                    return Some(item);
                }
                if let Some(found) = item.children_mut().and_then(|items| find(items, id)) {
                    return Some(found);
                }
            }
            None
        }
        find(&mut self.roots, id)
    }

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

    pub fn siblings_mut(&mut self, parent: Option<&str>) -> Option<&mut Vec<Node>> {
        match parent {
            Some(id) => self.node_mut(id)?.children_mut(),
            None => Some(&mut self.roots),
        }
    }

    pub fn insert(&mut self, mut node: Node, parent: Option<&str>) -> Result<String, String> {
        let depth = match (node.kind(), parent) {
            (Kind::Collection, None) => 0,
            (Kind::Collection, Some(_)) | (_, None) => return Err("Choose a valid parent.".into()),
            (_, Some(id)) => self.path(id).len(),
        };
        if depth + node_depth(&node) > MAX_DEPTH {
            return Err("Folders can be nested up to 80 levels deep.".into());
        }
        let siblings = self
            .siblings_mut(parent)
            .ok_or("Choose a collection or folder.")?;
        node.name = unique_name(&node.name, siblings.iter().map(|s| s.name.as_str()));
        let id = node.id.clone();
        siblings.push(node);
        Ok(id)
    }

    pub fn duplicate_request(&mut self, source: &str) -> Result<String, String> {
        let path = self.path(source);
        let parent = path
            .iter()
            .rev()
            .nth(1)
            .ok_or("Select a request to duplicate.")?
            .id
            .clone();
        let siblings = self
            .siblings_mut(Some(&parent))
            .ok_or("Parent folder not found.")?;
        let position = siblings
            .iter()
            .position(|node| node.id == source && node.kind() == Kind::Request)
            .ok_or("Select a request to duplicate.")?;
        let mut copy = siblings[position].clone();
        copy.id = id();
        copy.name = unique_name(
            &format!("{} (copy)", copy.name),
            siblings.iter().map(|node| node.name.as_str()),
        );
        let id = copy.id.clone();
        siblings.insert(position + 1, copy);
        Ok(id)
    }

    pub fn remove(&mut self, id: &str) -> Option<Node> {
        let path = self.path(id);
        if path.is_empty() {
            return None;
        }
        let parent = path.iter().rev().nth(1).map(|node| node.id.clone());
        let siblings = self.siblings_mut(parent.as_deref())?;
        let position = siblings.iter().position(|node| node.id == id)?;
        Some(siblings.remove(position))
    }

    pub fn move_node(&mut self, id: &str, destination: &str) -> Result<(), String> {
        let source = self.path(id);
        let node = source.last().ok_or("Item not found.")?;
        let target = self.path(destination);
        if node.kind() == Kind::Collection
            || !target
                .last()
                .is_some_and(|node| node.kind() != Kind::Request)
            || target.iter().any(|node| node.id == id)
        {
            return Err("Choose a collection or a folder outside this item.".into());
        }
        if target.len() + node_depth(node) > MAX_DEPTH {
            return Err("Folders can be nested up to 80 levels deep.".into());
        }
        let node = self.remove(id).ok_or("Item not found.")?;
        self.insert(node, Some(destination))?;
        Ok(())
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

fn node_depth(node: &Node) -> usize {
    node.children()
        .iter()
        .map(|child| 1 + node_depth(child))
        .max()
        .unwrap_or(0)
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

fn validate_nodes<'a>(
    items: &'a [Node],
    depth: usize,
    fragment: bool,
    environments: &HashSet<&str>,
    ids: &mut HashSet<&'a str>,
) -> Result<(), String> {
    if !items.is_empty() && depth > MAX_DEPTH {
        return Err("Folders can be nested up to 80 levels deep.".into());
    }
    for item in items {
        validate_id(&item.id, &item.name, ids)?;
        if !fragment && depth == 0 && item.kind() != Kind::Collection
            || depth > 0 && item.kind() == Kind::Collection
        {
            return Err("Collections must be at the workspace root.".into());
        }
        if !matches!(item.env.as_str(), INHERIT | NONE) && !environments.contains(item.env.as_str())
        {
            return Err("The item references a missing environment.".into());
        }
        validate_nodes(item.children(), depth + 1, fragment, environments, ids)?;
    }
    Ok(())
}
