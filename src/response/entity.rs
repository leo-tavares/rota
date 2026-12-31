use std::{
    io::{self, Read},
    sync::LazyLock,
};

use encoding_rs::Encoding;
use flate2::bufread::{GzDecoder, ZlibDecoder};
use regex::Regex;

use crate::transport::{PREVIEW_LIMIT, Reply};

use super::Mode;

pub(super) struct Media {
    pub(super) mime: String,
    pub(super) charset: String,
    pub(super) column_headers: bool,
}

impl Media {
    pub(super) fn new(reply: &Reply) -> Self {
        let header = reply
            .headers
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case("content-type"));
        let mut parts = header.map_or("", |(_, value)| value).split(';');
        let mut media = Self {
            mime: parts.next().unwrap_or_default().trim().to_ascii_lowercase(),
            charset: String::new(),
            column_headers: false,
        };
        for (key, value) in parts.filter_map(|part| part.split_once('=')) {
            let value = value.trim().trim_matches('"');
            match key.trim().to_ascii_lowercase().as_str() {
                "charset" => media.charset = value.to_ascii_lowercase(),
                "header" => media.column_headers = value.eq_ignore_ascii_case("present"),
                _ => {}
            }
        }
        media
    }
}

pub(super) fn detect(mime: &str, data: &[u8]) -> Mode {
    match mime {
        "application/x-ndjson"
        | "application/ndjson"
        | "application/jsonl"
        | "application/jsonlines"
        | "application/json-lines" => Mode::Lines,
        "text/csv" | "application/csv" => Mode::Csv,
        "text/tab-separated-values" => Mode::Tsv,
        "image/png" => Mode::Png,
        _ if mime.ends_with("/json") || mime.ends_with("+json") => Mode::Json,
        _ if mime.ends_with("/xml") || mime.ends_with("+xml") => Mode::Xml,
        "" | "text/plain" => {
            if mime.is_empty() && data.starts_with(b"\x89PNG\r\n\x1a\n") {
                return Mode::Png;
            }
            let first = data
                .strip_prefix(b"\xef\xbb\xbf")
                .unwrap_or(data)
                .iter()
                .find(|byte| !byte.is_ascii_whitespace());
            if matches!(first, Some(b'{' | b'[')) {
                return Mode::Json;
            }
            if mime.is_empty() && !has_unicode_bom(data) {
                let sample = &data[..data.len().min(2048)];
                let binary = sample
                    .iter()
                    .any(|&b| b < 32 && !matches!(b, 9 | 10 | 12 | 13));
                let bad_utf8 = std::str::from_utf8(sample)
                    .is_err_and(|error| error.error_len().is_some() || sample.len() == data.len());
                if binary || bad_utf8 {
                    return Mode::Hex;
                }
            }
            Mode::Text
        }
        _ if mime.starts_with("text/")
            || [
                "/yaml",
                "+yaml",
                "/x-yaml",
                "/javascript",
                "/x-www-form-urlencoded",
                "/graphql",
                "/toml",
            ]
            .iter()
            .any(|suffix| mime.ends_with(suffix)) =>
        {
            Mode::Text
        }
        _ => Mode::Hex,
    }
}

fn has_unicode_bom(data: &[u8]) -> bool {
    data.starts_with(b"\xff\xfe")
        || data.starts_with(b"\xfe\xff")
        || data.starts_with(b"\x00\x00\xfe\xff")
}

pub(super) fn decode_entity(reply: &Reply) -> Result<(Vec<u8>, bool), String> {
    let encodings: Vec<_> = reply
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("content-encoding"))
        .flat_map(|(_, value)| value.split(','))
        .map(str::trim)
        .collect();
    let mut data = reply.data.clone();
    let mut clipped = reply.truncated;
    for coding in encodings.into_iter().rev() {
        let mut output = Vec::new();
        let (result, trailing) = match coding.to_ascii_lowercase().as_str() {
            "" | "identity" => continue,
            "gzip" => {
                let mut decoder = GzDecoder::new(data.as_slice());
                let result = decoder
                    .by_ref()
                    .take((PREVIEW_LIMIT + 1) as u64)
                    .read_to_end(&mut output);
                (result, !decoder.get_ref().is_empty())
            }
            "deflate" => {
                let mut decoder = ZlibDecoder::new(data.as_slice());
                let result = decoder
                    .by_ref()
                    .take((PREVIEW_LIMIT + 1) as u64)
                    .read_to_end(&mut output);
                (result, !decoder.get_ref().is_empty())
            }
            _ => return Err(format!("Unsupported content encoding: {coding}.")),
        };
        if let Err(error) = result {
            if !clipped || error.kind() != io::ErrorKind::UnexpectedEof {
                return Err(format!("Invalid compressed response: {error}."));
            }
        } else if trailing && output.len() <= PREVIEW_LIMIT {
            return Err("Unexpected data after the compressed stream.".into());
        }
        clipped |= output.len() > PREVIEW_LIMIT;
        output.truncate(PREVIEW_LIMIT);
        data = output;
    }
    Ok((data, clipped))
}

pub(super) fn decode_text(data: &[u8], charset: &str, xml: bool) -> (String, &'static str) {
    const REPLACED: &str = "Some characters could not be decoded and were replaced.";
    static XML_CHARSET: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r#"^<\?xml\s+[^?]*?\bencoding\s*=\s*["']([\w.-]+)["']"#).unwrap()
    });
    let label = if charset.is_empty() && xml && !has_unicode_bom(data) {
        std::str::from_utf8(&data[..data.len().min(256)])
            .ok()
            .and_then(|prefix| XML_CHARSET.captures(prefix))
            .and_then(|fields| fields.get(1))
            .map_or("", |matched| matched.as_str())
    } else {
        charset
    };
    let utf32 = match label.to_ascii_lowercase().as_str() {
        "utf-32le" => Some((true, 0)),
        "utf-32be" => Some((false, 0)),
        "" | "utf-32" if data.starts_with(b"\xff\xfe\x00\x00") => Some((true, 4)),
        "" | "utf-32" if data.starts_with(b"\x00\x00\xfe\xff") => Some((false, 4)),
        _ => None,
    };
    if let Some((little, skip)) = utf32 {
        let mut output = String::new();
        let (units, remainder) = data[skip..].as_chunks::<4>();
        let mut failed = false;
        for &unit in units {
            let value = if little {
                u32::from_le_bytes(unit)
            } else {
                u32::from_be_bytes(unit)
            };
            let ch = char::from_u32(value);
            failed |= ch.is_none();
            output.push(ch.unwrap_or('\u{fffd}'));
        }
        if !remainder.is_empty() {
            output.push('\u{fffd}');
            failed = true;
        }
        return (output, if failed { REPLACED } else { "" });
    }
    if matches!(
        label.to_ascii_lowercase().as_str(),
        "iso-8859-1" | "latin-1" | "latin1"
    ) {
        return (data.iter().map(|&byte| char::from(byte)).collect(), "");
    }
    let encoding = if label.is_empty() || label.eq_ignore_ascii_case("utf-16") {
        Encoding::for_bom(data).map_or(Some(encoding_rs::UTF_8), |(encoding, _)| Some(encoding))
    } else {
        Encoding::for_label(label.as_bytes())
    };
    match encoding {
        Some(encoding) => {
            let (text, _, replaced) = encoding.decode(data);
            (text.into_owned(), if replaced { REPLACED } else { "" })
        }
        None => (
            String::from_utf8_lossy(data).into_owned(),
            "Unsupported character set. Showing a UTF-8 preview.",
        ),
    }
}
