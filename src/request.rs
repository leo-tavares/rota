mod auth;
mod input;
mod proxy;

use std::path::Path;

use hyper::{
    HeaderMap, Method,
    header::{self, HeaderName, HeaderValue},
};

use thiserror::Error;
use url::{Url, form_urlencoded};

use crate::{
    model::{BodyKind, State},
    template::Variables,
};

pub use crate::template::ExpansionError;
pub use auth::Approval;
pub use input::{paste_headers, paste_pairs};
pub use proxy::{PLAIN_PROXY_MESSAGE, Proxy, configured_proxy};

use input::{expand_pairs, header_value, valid_authority, validate_json_body};

pub const METHODS: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT",
];

#[derive(Debug, Error)]
pub enum InputError {
    #[error("{0}")]
    Field(String),
    #[error(transparent)]
    Expansion(#[from] ExpansionError),
    #[error("Invalid JSON at line {line}, column {column}. {detail}")]
    Json {
        line: usize,
        column: usize,
        position: usize,
        detail: String,
    },
    #[error("Authorize this origin to send credentials to {}.", .0.origin)]
    Approval(Approval),
}

pub enum Payload {
    None,
    Bytes(Vec<u8>),
    File(String),
}

pub struct Prepared {
    pub method: Method,
    pub url: Url,
    pub target: String,
    pub headers: HeaderMap,
    pub payload: Payload,
    pub proxy: Option<Proxy>,
}

impl Prepared {
    pub(crate) fn host(&self) -> &str {
        self.url
            .host_str()
            .unwrap_or_default()
            .trim_matches(['[', ']'])
    }

    pub(crate) fn port(&self) -> u16 {
        self.url.port_or_known_default().unwrap_or_default()
    }

    pub(crate) fn authority(&self) -> String {
        format!(
            "{}:{}",
            self.url.host_str().unwrap_or_default(),
            self.port()
        )
    }
}

pub fn prepare(state: &State, id: &str, with_auth: bool) -> Result<Prepared, InputError> {
    let path = state.path(id);
    let request = path
        .last()
        .and_then(|node| node.request())
        .ok_or_else(|| field("Select a request."))?;
    let environment = state.active_env(&path);
    let mut variables = Variables::new(state.environment(environment))?;
    let method = Method::from_bytes(request.method.trim().as_bytes())
        .map_err(|_| field("Enter a valid HTTP method."))?;
    let raw_url = variables.expand(&request.url)?;
    let raw_url = raw_url.trim();
    if raw_url.chars().any(char::is_control) {
        return Err(field("Remove control characters from the URL."));
    }
    let mut url = Url::parse(raw_url)
        .map_err(|_| field("Enter a full URL starting with http:// or https://."))?;
    if !matches!(url.scheme(), "http" | "https") || !url.has_host() {
        return Err(field("Enter a full URL starting with http:// or https://."));
    }
    let user_info = raw_url.split_once("://").is_some_and(|(_, text)| {
        text.split(['/', '\\', '?', '#'])
            .next()
            .unwrap_or("")
            .contains('@')
    });
    if user_info || !url.username().is_empty() || url.password().is_some() {
        return Err(field("Set credentials on the Auth tab."));
    }
    if url.port() == Some(0) {
        return Err(field("Invalid port."));
    }
    url.set_fragment(None);
    let query = expand_pairs(&request.params, &mut variables)?;
    if !query.is_empty() {
        url.query_pairs_mut().extend_pairs(query);
    }
    let mut target = url.path().to_owned();
    if let Some(query) = url.query() {
        target.push('?');
        target.push_str(query);
    }
    let mut headers = HeaderMap::new();
    for (key, value) in expand_pairs(&request.headers, &mut variables)? {
        let name = HeaderName::from_bytes(key.as_bytes())
            .map_err(|_| field(format!("Invalid HTTP header name: {key}")))?;
        headers.append(name, header_value(&key, &value)?);
    }

    if method == Method::CONNECT {
        let explicit = variables.expand(&request.target)?;
        target = explicit.trim().to_owned();
        if target.is_empty() {
            target = format!(
                "{}:{}",
                url.host_str().unwrap(),
                url.port_or_known_default().unwrap()
            );
        }
        let authority = valid_authority(&target)
            .filter(|authority| authority.port_u16().is_some_and(|port| port > 0));
        if authority.is_none() {
            return Err(field("Invalid CONNECT target. Use host:port."));
        }
    }
    if !headers.contains_key(header::HOST) {
        let authority = if method == Method::CONNECT {
            &target
        } else {
            &url[url::Position::BeforeHost..url::Position::AfterPort]
        };
        headers.insert(header::HOST, header_value("Host", authority)?);
    }
    if headers.contains_key(header::TRANSFER_ENCODING) {
        return Err(field(
            "Remove the Transfer-Encoding header. Rota handles message framing automatically.",
        ));
    }

    let payload = match request.body_kind {
        BodyKind::None => Payload::None,
        BodyKind::Json | BodyKind::Text => {
            let text = variables.expand(&request.body)?;
            if request.body_kind == BodyKind::Json {
                validate_json_body(&request.body, &text, &variables)?;
            }
            Payload::Bytes(text.into_bytes())
        }
        BodyKind::Form => {
            let pairs = expand_pairs(&request.form, &mut variables)?;
            Payload::Bytes(
                form_urlencoded::Serializer::new(String::new())
                    .extend_pairs(pairs)
                    .finish()
                    .into_bytes(),
            )
        }
        BodyKind::File => {
            if !Path::new(&request.file).is_file() {
                return Err(field("Select a local file for the request body."));
            }
            Payload::File(request.file.clone())
        }
    };
    if let Some(content_type) = match request.body_kind {
        BodyKind::None => None,
        BodyKind::Json => Some("application/json"),
        BodyKind::Text => Some("text/plain; charset=utf-8"),
        BodyKind::Form => Some("application/x-www-form-urlencoded"),
        BodyKind::File => Some("application/octet-stream"),
    } {
        headers
            .entry(header::CONTENT_TYPE)
            .or_insert(HeaderValue::from_static(content_type));
    }

    let proxy = proxy::for_request(state.proxy.as_ref(), &url, &headers)?;
    let mut request = Prepared {
        method,
        url,
        target,
        headers,
        payload,
        proxy,
    };
    if with_auth && !request.headers.contains_key(header::AUTHORIZATION) {
        auth::apply(state, &path, environment, &mut variables, &mut request)?;
    }
    Ok(request)
}

fn field(message: impl Into<String>) -> InputError {
    InputError::Field(message.into())
}
