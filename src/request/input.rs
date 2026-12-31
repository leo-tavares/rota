use std::{str::FromStr, sync::LazyLock};

use hyper::{
    header::{HeaderName, HeaderValue},
    http::uri::Authority,
};
use regex::Regex;
use url::form_urlencoded;

use crate::{model::Pair, template::Variables};

use super::{InputError, field};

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

pub(super) fn valid_authority(value: &str) -> Option<Authority> {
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

pub(super) fn header_value(key: &str, text: &str) -> Result<HeaderValue, InputError> {
    let latin_one = text
        .chars()
        .map(|ch| u8::try_from(ch as u32))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| field(format!("Unsupported HTTP/1.1 character in header {key}")))?;
    HeaderValue::from_bytes(&latin_one)
        .map_err(|_| field(format!("Invalid value for header {key}")))
}

pub(super) fn expand_pairs(
    pairs: &[Pair],
    variables: &mut Variables<'_>,
) -> Result<Vec<(String, String)>, InputError> {
    pairs
        .iter()
        .filter(|row| row.enabled && !(row.key.is_empty() && row.value.is_empty()))
        .map(|row| Ok((variables.expand(&row.key)?, variables.expand(&row.value)?)))
        .collect()
}

pub(super) fn validate_json_body(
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
