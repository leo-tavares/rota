use std::{fmt::Write, path::Path, str::FromStr, sync::LazyLock};

use base64::{Engine, engine::general_purpose::STANDARD};
use hyper::{
    HeaderMap, Method,
    header::{self, HeaderName, HeaderValue},
    http::uri::Authority,
};
use regex::Regex;
use sha2::{Digest, Sha256};
use thiserror::Error;
use url::{Host, Url, form_urlencoded};

pub use crate::template::ExpansionError;
use crate::{
    model::{AuthMode, BodyKind, Pair, ProxyScheme, ProxySettings, State},
    template::{VARIABLE, Variables},
};

pub const METHODS: &[&str] = &[
    "GET", "POST", "PUT", "PATCH", "DELETE", "HEAD", "OPTIONS", "TRACE", "CONNECT",
];
pub const PLAIN_PROXY_MESSAGE: &str = "This proxy uses HTTP. Open proxy settings to allow unencrypted credentials or switch to HTTPS.";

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

#[derive(Clone)]
pub struct Proxy {
    pub(crate) scheme: ProxyScheme,
    pub(crate) host: String,
    pub(crate) port: u16,
    pub(crate) authorization: Option<HeaderValue>,
    pub(crate) allow_plain_auth: bool,
    bypass: Vec<String>,
}

impl Proxy {
    pub fn check_auth(&self) -> Result<(), InputError> {
        if self.scheme == ProxyScheme::Http
            && self.authorization.is_some()
            && !self.allow_plain_auth
        {
            return Err(field(PLAIN_PROXY_MESSAGE));
        }
        Ok(())
    }

    fn bypasses(&self, host: &str) -> bool {
        let host = host.trim_end_matches('.').to_ascii_lowercase();
        self.bypass.iter().any(|pattern| {
            if let Some(suffix) = pattern.strip_prefix('*') {
                host.ends_with(suffix)
            } else {
                host == *pattern
            }
        })
    }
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

pub fn configured_proxy(settings: &ProxySettings) -> Result<Option<Proxy>, InputError> {
    if !settings.enabled {
        return Ok(None);
    }
    let host = proxy_hostname(settings.host.trim())
        .ok_or_else(|| field("Enter a hostname or IP address without a scheme or port."))?;
    let port = settings.port.trim();
    let port = port
        .bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| port.parse::<u16>().ok())
        .flatten()
        .filter(|port| *port != 0)
        .ok_or_else(|| field("Enter a port from 1 to 65535."))?;
    let mut bypass = Vec::new();
    for pattern in settings
        .bypass
        .split(',')
        .map(str::trim)
        .filter(|item| !item.is_empty())
    {
        let host = proxy_hostname(pattern.strip_prefix("*.").unwrap_or(pattern)).ok_or_else(|| {
            field("Separate hosts or IP addresses with commas, for example localhost, *.example.com.")
        })?;
        bypass.push(if pattern.starts_with("*.") {
            format!("*.{host}")
        } else {
            host
        });
    }
    let authorization = if settings.authenticate {
        if settings.username.trim().is_empty() || settings.username.contains(':') {
            return Err(field("Enter a username without a colon."));
        }
        Some(basic(&settings.username, &settings.password)?)
    } else {
        None
    };
    Ok(Some(Proxy {
        scheme: settings.scheme,
        host,
        port,
        authorization,
        bypass,
        allow_plain_auth: settings.allow_plain_auth,
    }))
}

fn proxy_hostname(input: &str) -> Option<String> {
    if input.is_empty()
        || input
            .chars()
            .any(|ch| ch.is_whitespace() || ch.is_control() || "/@\\?#%".contains(ch))
    {
        return None;
    }
    if input.contains(':') {
        let address = input
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(input);
        return address
            .parse::<std::net::Ipv6Addr>()
            .ok()
            .map(|address| address.to_string());
    }
    let Host::Domain(domain) = Host::parse(input.trim_end_matches('.')).ok()? else {
        return Host::parse(input).ok().and_then(|host| match host {
            Host::Ipv4(address) => Some(address.to_string()),
            _ => None,
        });
    };
    if domain.len() > 253
        || domain.split('.').any(|label| {
            label.is_empty()
                || label.len() > 63
                || label.starts_with('-')
                || label.ends_with('-')
                || !label
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        })
    {
        return None;
    }
    Some(domain)
}

pub fn paste_headers(text: &str) -> Result<Vec<Pair>, InputError> {
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| {
            let (name, value) = line
                .split_once(':')
                .ok_or_else(|| field("Use one Name: value header per line."))?;
            if HeaderName::from_bytes(name.trim().as_bytes()).is_err() {
                return Err(field(format!("Invalid HTTP header name: {}", name.trim())));
            }
            Ok(Pair::new(name.trim(), value.trim()))
        })
        .collect()
}

pub fn paste_pairs(text: &str) -> Vec<Pair> {
    let text = text.trim().trim_start_matches('?');
    text.lines()
        .flat_map(|line| form_urlencoded::parse(line.trim().as_bytes()))
        .map(|(key, value)| Pair::new(key.into_owned(), value.into_owned()))
        .collect()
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

    let mut proxy = state
        .proxy
        .as_ref()
        .map(configured_proxy)
        .transpose()?
        .flatten();
    if let Some(settings) = &proxy {
        if headers.contains_key(header::PROXY_AUTHORIZATION) {
            return Err(field(
                "Set up proxy authentication in Proxy and remove the Proxy-Authorization request header.",
            ));
        }
        if settings.bypasses(url.host_str().unwrap().trim_matches(['[', ']'])) {
            proxy = None;
        } else {
            settings.check_auth()?;
        }
    }

    if with_auth && !headers.contains_key(header::AUTHORIZATION) {
        let source = State::auth_source(&path);
        if let Some(source) = source {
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
                let origin = origin(&url);
                let authorities = headers
                    .get_all(header::HOST)
                    .iter()
                    .map(|value| value.to_str().unwrap_or_default())
                    .chain((method == Method::CONNECT).then_some(target.as_str()));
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
    }
    Ok(Prepared {
        method,
        url,
        target,
        headers,
        payload,
        proxy,
    })
}

fn origin(url: &Url) -> String {
    format!(
        "{}://{}:{}",
        url.scheme(),
        url.host_str().unwrap(),
        url.port_or_known_default().unwrap_or(0)
    )
}

fn valid_authority(value: &str) -> Option<Authority> {
    static AUTHORITY: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^(?:\[[0-9a-fA-F:.]+\]|[A-Za-z0-9._-]+)(?::[0-9]{1,5})?$").unwrap()
    });
    if !AUTHORITY.is_match(value) {
        return None;
    }
    let authority = Authority::from_str(value).ok()?;
    if value
        .rsplit_once(':')
        .is_some_and(|(_, port)| !port.contains(']'))
        && authority.port_u16().is_none()
    {
        return None;
    }
    Some(authority)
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

fn basic(username: &str, password: &str) -> Result<HeaderValue, InputError> {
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

fn header_value(key: &str, text: &str) -> Result<HeaderValue, InputError> {
    let latin_one = text
        .chars()
        .map(|ch| u8::try_from(ch as u32))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| field(format!("Unsupported HTTP/1.1 character in header {key}")))?;
    HeaderValue::from_bytes(&latin_one)
        .map_err(|_| field(format!("Invalid value for header {key}")))
}

fn expand_pairs(
    pairs: &[Pair],
    variables: &mut Variables<'_>,
) -> Result<Vec<(String, String)>, InputError> {
    pairs
        .iter()
        .filter(|row| row.enabled && !(row.key.is_empty() && row.value.is_empty()))
        .map(|row| Ok((variables.expand(&row.key)?, variables.expand(&row.value)?)))
        .collect()
}

fn validate_json_body(
    source: &str,
    expanded: &str,
    variables: &Variables<'_>,
) -> Result<(), InputError> {
    if let Err(error) = serde_json::from_str::<serde_json::Value>(expanded) {
        let start = if error.line() <= 1 {
            0
        } else {
            expanded
                .match_indices('\n')
                .nth(error.line() - 2)
                .map_or(expanded.len(), |(pos, _)| pos + 1)
        };
        let position = variables.source_position(source, start + error.column().saturating_sub(1));
        let position = (0..=position)
            .rev()
            .find(|&pos| source.is_char_boundary(pos))
            .unwrap_or(0);
        let before = &source[..position];
        let line = before.bytes().filter(|&byte| byte == b'\n').count() + 1;
        let column = before.rsplit('\n').next().unwrap_or("").chars().count() + 1;
        return Err(InputError::Json {
            line,
            column,
            position,
            detail: error.to_string(),
        });
    }
    Ok(())
}

fn field(message: impl Into<String>) -> InputError {
    InputError::Field(message.into())
}
