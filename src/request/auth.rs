use std::fmt::Write;

use base64::{Engine, engine::general_purpose::STANDARD};
use hyper::{
    Method,
    header::{self, HeaderValue},
};
use sha2::{Digest, Sha256};
use url::Url;

use crate::{
    model::{AuthMode, Node, State},
    template::{VARIABLE, Variables},
};

use super::{
    InputError, Prepared, field,
    input::{header_value, valid_authority},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Approval {
    pub origin: String,
    pub source: String,
    pub scope: String,
}

impl Approval {
    pub fn allow(self, state: &mut State) {
        let approved = state.auth_origins.entry(self.scope).or_default();
        if !approved.contains(&self.origin) {
            approved.push(self.origin);
        }
    }
}

pub(super) fn apply(
    state: &State,
    path: &[&Node],
    environment: &str,
    variables: &mut Variables<'_>,
    request: &mut Prepared,
) -> Result<(), InputError> {
    let Prepared {
        url,
        target,
        method,
        headers,
        ..
    } = request;
    if let Some(source) = State::auth_source(path) {
        let (value, mode, binding) = match source.auth.mode {
            AuthMode::Bearer => {
                let token = variables.expand(&source.auth.token)?;
                if token.trim().is_empty() {
                    return Err(field("Enter a bearer token on the Auth tab."));
                }
                (
                    Some(header_value("Authorization", &format!("Bearer {token}"))?),
                    "bearer",
                    vec![source.auth.token.as_str()],
                )
            }
            AuthMode::Basic => {
                let username = variables.expand(&source.auth.username)?;
                if username.contains(':') {
                    return Err(field("Basic Auth usernames cannot contain a colon."));
                }
                let password = variables.expand(&source.auth.password)?;
                (
                    Some(basic(&username, &password)?),
                    "basic",
                    vec![source.auth.username.as_str(), source.auth.password.as_str()],
                )
            }
            _ => (None, "", Vec::new()),
        };
        if let Some(mut value) = value {
            let origin = origin(url);
            let authorities = headers
                .get_all(header::HOST)
                .iter()
                .map(|value| value.to_str().unwrap_or_default())
                .chain((*method == Method::CONNECT).then_some(target.as_str()));
            for authority in authorities {
                if valid_authority(authority).is_none() {
                    return Err(field(
                        "The Host header must match the URL before you can send credentials.",
                    ));
                }
                let authority_origin = Url::parse(&format!("{}://{authority}", url.scheme()))
                    .ok()
                    .map(|url| self::origin(&url));
                if authority_origin.as_deref() != Some(&origin) {
                    return Err(field(
                        "The Host header or CONNECT target differs from the URL origin. Match the origin before sending credentials.",
                    ));
                }
            }
            let scope = auth_scope(&source.id, mode, &binding, environment);
            if !state
                .auth_origins
                .get(&scope)
                .is_some_and(|origins| origins.contains(&origin))
            {
                return Err(InputError::Approval(Approval {
                    origin,
                    source: source.name.clone(),
                    scope,
                }));
            }
            value.set_sensitive(true);
            headers.insert(header::AUTHORIZATION, value);
        }
    }
    Ok(())
}

fn origin(url: &Url) -> String {
    format!(
        "{}://{}:{}",
        url.scheme(),
        url.host_str().unwrap(),
        url.port_or_known_default().unwrap_or(0)
    )
}

fn auth_scope(id: &str, mode: &str, values: &[&str], environment: &str) -> String {
    let environment = values
        .iter()
        .any(|value| VARIABLE.is_match(value))
        .then_some(environment);
    let binding = serde_json::to_string(&(id, mode, values, environment)).unwrap();
    // The original client hashes JSON with Python's ASCII escaping.
    let mut ascii = String::new();
    for ch in binding.chars() {
        if ch.is_ascii() && ch != '\u{7f}' {
            ascii.push(ch);
        } else {
            for unit in ch.encode_utf16(&mut [0; 2]) {
                write!(&mut ascii, "\\u{unit:04x}").unwrap();
            }
        }
    }
    format!("{:x}", Sha256::digest(ascii))
}

pub(super) fn basic(username: &str, password: &str) -> Result<HeaderValue, InputError> {
    let mut value = header_value(
        "Authorization",
        &format!(
            "Basic {}",
            STANDARD.encode(format!("{username}:{password}"))
        ),
    )?;
    value.set_sensitive(true);
    Ok(value)
}
