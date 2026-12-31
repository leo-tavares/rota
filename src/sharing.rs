use std::{
    collections::{BTreeSet, HashMap, HashSet},
    ops::Range,
    sync::LazyLock,
};

use regex::Regex;
use serde::{Deserialize, Serialize};

use crate::{
    json_text::{TEMPLATE_JSON_TOKEN, validate as validate_json},
    model::{
        Auth, AuthMode, BodyKind, Environment, INHERIT, Kind, NONE, Node, Request, State, id,
        unique_name,
    },
    template::{VARIABLE, Variables},
    workspace::{Error, parse},
};

pub const FORMAT: &str = "relay-http";

static SECRET_NAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
    r"(?i)authorization|cookie|password|passwd|secret|token|api.?key|credential|senha|^(?:pwd|passphrase|session[_-]?id|signature|x-amz-signature|private[_-]?key|x[-_]auth)$"
).unwrap()
});
static AUTH_PREFIX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:bearer|basic)\s+").unwrap());
static AUTHORITY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*(?:[a-z][a-z0-9+.-]*:|\{\{[^{}]+\}\}:)?//([^/?#]*)").unwrap()
});

pub fn sensitive_name(key: &str) -> bool {
    SECRET_NAME.is_match(key.trim())
}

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

    pub fn mask(
        &mut self,
        selected: Range<usize>,
        include: bool,
        omitted: &mut BTreeSet<String>,
    ) -> Result<(), Error> {
        let text = self.preview()?;
        let range = {
            let mut chars = text
                .char_indices()
                .map(|(index, _)| index)
                .chain(std::iter::once(text.len()));
            let start = chars.nth(selected.start);
            let end = selected
                .end
                .checked_sub(selected.start + 1)
                .and_then(|width| chars.nth(width));
            start.zip(end).map(|(start, end)| start..end)
        };
        let error = || invalid("Select only the value so the JSON stays valid.");
        let range = range.ok_or_else(error)?;
        let value = &text[range.clone()];
        let replacement = if value.starts_with("\\\"") && value.ends_with("\\\"") {
            "\\\"[redacted]\\\""
        } else if value.starts_with('"') && value.ends_with('"') {
            "\"[redacted]\""
        } else {
            "[redacted]"
        };
        let bodies = request_bodies(&self.roots);
        let candidate = |replacement| {
            let mut updated = text.clone();
            updated.replace_range(range.clone(), replacement);
            let draft = Self::decode(updated.as_bytes()).ok()?;
            for (id, (body, json)) in request_bodies(&draft.roots) {
                if json
                    && !body.trim().is_empty()
                    && bodies.get(&id).is_none_or(|(old, _)| *old != body)
                    && validate_json(&json_skeleton(body)).is_err()
                {
                    return None;
                }
            }
            Some(draft)
        };
        let mut draft = candidate(replacement)
            .or_else(|| {
                let scalar = serde_json::from_str::<serde_json::Value>(value).ok()?;
                if scalar.is_null() || scalar.is_number() || scalar.is_boolean() {
                    candidate("null")
                } else {
                    None
                }
            })
            .ok_or_else(error)?;
        if !include {
            omitted.extend(redact(&mut draft));
        }
        *self = draft;
        Ok(())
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

fn request_bodies(roots: &[Node]) -> HashMap<&str, (&str, bool)> {
    fn visit<'a>(items: &'a [Node], bodies: &mut HashMap<&'a str, (&'a str, bool)>) {
        for node in items {
            if let Some(request) = node.request() {
                bodies.insert(&node.id, (&request.body, is_json(request)));
            }
            visit(node.children(), bodies);
        }
    }
    let mut bodies = HashMap::new();
    visit(roots, &mut bodies);
    bodies
}

fn redact(package: &mut Package) -> BTreeSet<String> {
    let original = package.environments.clone();
    let mut redaction = Redaction {
        variables: original
            .iter()
            .filter_map(|env| {
                Variables::new(Some(env))
                    .ok()
                    .map(|variables| (env.id.as_str(), variables))
            })
            .collect(),
        refs: HashMap::new(),
        omitted: BTreeSet::new(),
    };
    redact_nodes(
        &mut package.roots,
        &package.default_env,
        &Auth::default(),
        &mut redaction,
    );
    for (env, original) in package.environments.iter_mut().zip(&original) {
        let id = env.id.as_str();
        for row in &mut env.variables {
            if row.secret || redaction.sensitive(id, &row.key) {
                redaction
                    .refs
                    .entry(id.into())
                    .or_default()
                    .insert(row.key.trim().into());
            }
            let text = row.value.trim_start();
            let lower = text.to_ascii_lowercase();
            if lower.starts_with("https://") || lower.starts_with("http://") {
                row.value = redaction.url(id, &row.value);
            } else if text.starts_with(['{', '['])
                && !text.starts_with("{{")
                && validate_json(text).is_ok()
            {
                row.value = redaction.json(id, &row.value);
            }
        }
        let names = redaction.refs.entry(id.into()).or_default();
        let mut pending: Vec<_> = names.iter().cloned().collect();
        while let Some(name) = pending.pop() {
            for row in original
                .variables
                .iter()
                .filter(|row| row.key.trim() == name)
            {
                for reference in references(&row.value) {
                    if names.insert(reference.clone()) {
                        pending.push(reference);
                    }
                }
            }
        }
        for row in &mut env.variables {
            if names.contains(row.key.trim()) {
                row.secret = true;
                if !row.value.is_empty() {
                    row.value.clear();
                    redaction.omitted.insert(section("Environment", &row.key));
                }
            }
        }
    }
    redaction.omitted
}

fn redact_nodes(
    nodes: &mut [Node],
    inherited_env: &str,
    inherited_auth: &Auth,
    redaction: &mut Redaction<'_>,
) {
    for node in nodes {
        let environment = if node.env == INHERIT {
            inherited_env.to_owned()
        } else {
            node.env.clone()
        };
        let auth = if node.auth.mode == AuthMode::Inherit {
            inherited_auth.clone()
        } else {
            node.auth.clone()
        };
        for (key, value) in [
            ("password", &mut node.auth.password),
            ("token", &mut node.auth.token),
        ] {
            if redaction.hide(&environment, value, "Auth", key, false) {
                value.clear();
            }
        }
        if let Some(request) = node.request_mut() {
            redaction.add_refs(&environment, &auth.password);
            redaction.add_refs(&environment, &auth.token);
            request.url = redaction.url(&environment, &request.url);
            for (label, rows) in [
                ("Params", &mut request.params),
                ("Headers", &mut request.headers),
                ("Form URL Encoded", &mut request.form),
            ] {
                for row in rows {
                    if redaction.sensitive(&environment, &row.key)
                        && redaction.hide(
                            &environment,
                            &row.value,
                            label,
                            &row.key,
                            label == "Headers",
                        )
                    {
                        row.value.clear();
                    }
                }
            }
            if is_json(request) {
                request.body = redaction.json(&environment, &request.body);
            }
        } else if let Some(children) = node.children_mut() {
            redact_nodes(children, &environment, &auth, redaction);
        }
    }
}

struct Redaction<'a> {
    variables: HashMap<&'a str, Variables<'a>>,
    refs: HashMap<String, HashSet<String>>,
    omitted: BTreeSet<String>,
}

impl Redaction<'_> {
    fn sensitive(&mut self, environment: &str, key: &str) -> bool {
        sensitive_name(key)
            || VARIABLE.is_match(key)
                && self
                    .variables
                    .get_mut(environment)
                    .and_then(|variables| variables.expand(key).ok())
                    .is_none_or(|key| sensitive_name(&key))
    }

    fn add_refs(&mut self, environment: &str, value: &str) {
        if VARIABLE.is_match(value) {
            self.refs
                .entry(environment.into())
                .or_default()
                .extend(references(value));
        }
    }

    fn hide(
        &mut self,
        environment: &str,
        value: &str,
        part: &str,
        key: &str,
        auth_header: bool,
    ) -> bool {
        self.add_refs(environment, value);
        let reference = if auth_header {
            AUTH_PREFIX.replace(value, "")
        } else {
            value.into()
        };
        let hidden = !value.is_empty() && !is_reference(reference.trim());
        if hidden {
            self.omitted.insert(section(part, key));
        }
        hidden
    }

    fn url(&mut self, environment: &str, url: &str) -> String {
        let mut clean = url.to_owned();
        if let Some(authority) = AUTHORITY.captures(url).and_then(|capture| capture.get(1))
            && let Some((userinfo, host)) = authority.as_str().rsplit_once('@')
        {
            for value in userinfo.splitn(2, ':') {
                self.add_refs(environment, &decode_component(value));
            }
            clean.replace_range(authority.range(), host);
            self.omitted.insert(section("URL", "username and password"));
        }
        let (base, fragment) = clean
            .split_once('#')
            .map_or((clean.as_str(), None), |(base, fragment)| {
                (base, Some(fragment))
            });
        let mut clean = if let Some((path, query)) = base.split_once('?') {
            format!("{path}?{}", self.query(environment, query, "URL"))
        } else {
            base.into()
        };
        if let Some(fragment) = fragment {
            clean.push('#');
            clean.push_str(&self.query(environment, fragment, "URL fragment"));
        }
        clean
    }

    fn query(&mut self, environment: &str, query: &str, section: &str) -> String {
        let mut clean = String::new();
        for chunk in query.split_inclusive(['&', ';']) {
            let pair = chunk.trim_end_matches(['&', ';']);
            let ending = &chunk[pair.len()..];
            if let Some((key, value)) = pair.split_once('=') {
                let decoded = decode_component(key);
                if self.sensitive(environment, &decoded)
                    && self.hide(
                        environment,
                        &decode_component(value),
                        section,
                        &decoded,
                        false,
                    )
                {
                    clean.push_str(key);
                    clean.push('=');
                    clean.push_str(ending);
                    continue;
                }
            }
            clean.push_str(chunk);
        }
        clean
    }

    fn json(&mut self, environment: &str, body: &str) -> String {
        if body.trim().is_empty() {
            return body.into();
        }
        if validate_json(&json_skeleton(body)).is_err() {
            self.add_refs(environment, body);
            self.omitted.insert(section("JSON body", "unable to parse"));
            return String::new();
        }
        let tokens: Vec<_> = TEMPLATE_JSON_TOKEN.find_iter(body).collect();
        let mut index = 0;
        let mut end = 0;
        let mut output = String::new();
        while let Some(window) = tokens.get(index..index + 3) {
            let [key, colon, value] = [window[0], window[1], window[2]];
            if !key.as_str().starts_with('"') || colon.as_str() != ":" {
                index += 1;
                continue;
            }
            let Ok(decoded) = serde_json::from_str::<String>(key.as_str()) else {
                index += 1;
                continue;
            };
            if !self.sensitive(environment, &decoded) {
                index += 2;
                continue;
            }
            let mut last = index + 2;
            if matches!(value.as_str(), "[" | "{") {
                let mut depth = 0;
                for (offset, token) in tokens[last..].iter().enumerate() {
                    depth += match token.as_str() {
                        "[" | "{" => 1,
                        "]" | "}" => -1,
                        _ => 0,
                    };
                    if depth == 0 {
                        last += offset;
                        break;
                    }
                }
            }
            let raw = &body[value.start()..tokens[last].end()];
            let content = serde_json::from_str::<String>(raw).unwrap_or_else(|_| raw.into());
            if raw != "null" && self.hide(environment, &content, "JSON body", &decoded, false) {
                output.push_str(&body[end..value.start()]);
                output.push_str("\"\"");
                end = tokens[last].end();
            }
            index = last + 1;
        }
        output.push_str(&body[end..]);
        output
    }
}

fn is_json(request: &Request) -> bool {
    request.body_kind == BodyKind::Json
        || request.body_kind == BodyKind::Text
            && request.headers.iter().any(|row| {
                row.enabled && row.key.trim().eq_ignore_ascii_case("content-type") && {
                    let mime = row
                        .value
                        .split(';')
                        .next()
                        .unwrap_or("")
                        .trim()
                        .to_ascii_lowercase();
                    mime.ends_with("/json") || mime.ends_with("+json")
                }
            })
}

fn json_skeleton(text: &str) -> String {
    TEMPLATE_JSON_TOKEN
        .replace_all(text, |capture: &regex::Captures<'_>| {
            if is_reference(&capture[0]) {
                "null".into()
            } else {
                capture[0].to_owned()
            }
        })
        .into_owned()
}

fn references(text: &str) -> impl Iterator<Item = String> + '_ {
    VARIABLE
        .captures_iter(text)
        .map(|capture| capture[1].trim().to_owned())
}

fn is_reference(value: &str) -> bool {
    VARIABLE
        .find(value)
        .is_some_and(|matched| matched.range() == (0..value.len()))
}

fn section(label: &str, key: &str) -> String {
    let detail: String = key
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .chars()
        .take(55)
        .collect();
    if detail.is_empty() {
        label.into()
    } else {
        format!("{label} · {detail}")
    }
}

fn decode_component(input: &str) -> String {
    let mut decoded = Vec::new();
    let mut bytes = input.bytes().peekable();
    while let Some(byte) = bytes.next() {
        let mut copy = bytes.clone();
        let escape = copy.next().zip(copy.next()).and_then(|(hi, lo)| {
            Some((char::from(hi).to_digit(16)? * 16 + char::from(lo).to_digit(16)?) as u8)
        });
        match (byte, escape) {
            (b'%', Some(value)) => {
                decoded.push(value);
                bytes = copy;
            }
            (b'+', _) => decoded.push(b' '),
            _ => decoded.push(byte),
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

fn invalid(message: impl Into<String>) -> Error {
    Error::Invalid(message.into())
}
