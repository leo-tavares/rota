use hyper::{
    HeaderMap,
    header::{self, HeaderValue},
};
use url::{Host, Url};

use crate::model::{ProxyScheme, ProxySettings};

use super::{InputError, auth::basic, field};

pub const PLAIN_PROXY_MESSAGE: &str = "This proxy uses HTTP. Open proxy settings to allow unencrypted credentials or switch to HTTPS.";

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

pub(super) fn for_request(
    settings: Option<&ProxySettings>,
    url: &Url,
    headers: &HeaderMap,
) -> Result<Option<Proxy>, InputError> {
    let mut proxy = settings.map(configured_proxy).transpose()?.flatten();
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
    Ok(proxy)
}
