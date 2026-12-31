use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use super::{Auth, INHERIT, MAX_DEPTH, NONE, Request, State, id, unique_name, validate_id};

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

impl State {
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

fn node_depth(node: &Node) -> usize {
    node.children()
        .iter()
        .map(|child| 1 + node_depth(child))
        .max()
        .unwrap_or(0)
}

pub(super) fn validate_nodes<'a>(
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
