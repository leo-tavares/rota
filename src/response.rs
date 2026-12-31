use std::{
    fmt::Write as _,
    io::{self, Cursor, Read},
    sync::LazyLock,
};

use base64::{Engine, engine::general_purpose::STANDARD};
use encoding_rs::Encoding;
use flate2::bufread::{GzDecoder, ZlibDecoder};
use regex::Regex;

use crate::{
    json_text::{JSON_TOKEN, validate},
    transport::{PREVIEW_LIMIT, Reply},
};

const HEX_LIMIT: usize = 16 * 1024;
const ROW_LIMIT: usize = 500;
const COLUMN_LIMIT: usize = 64;
const LIMIT_NOTE: &str = "Preview limited to the first 512 KiB.";

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum Mode {
    #[default]
    Auto,
    Json,
    Lines,
    Xml,
    Csv,
    Tsv,
    Text,
    Raw,
    Png,
    Hex,
    Base64,
}

impl Mode {
    pub const ALL: [Self; 11] = [
        Self::Auto,
        Self::Json,
        Self::Lines,
        Self::Xml,
        Self::Csv,
        Self::Tsv,
        Self::Text,
        Self::Raw,
        Self::Png,
        Self::Hex,
        Self::Base64,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Auto => "Auto",
            Self::Json => "JSON",
            Self::Lines => "JSON Lines",
            Self::Xml => "XML",
            Self::Csv => "CSV",
            Self::Tsv => "TSV",
            Self::Text => "Text",
            Self::Raw => "Raw",
            Self::Png => "PNG",
            Self::Hex => "Hex",
            Self::Base64 => "Base64",
        }
    }
}

pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

pub struct XmlRow {
    pub parent: Option<usize>,
    pub label: String,
    pub value: String,
}

pub struct Image {
    pub size: [usize; 2],
    pub rgba: Vec<u8>,
}

pub enum Preview {
    Text,
    Table(Table),
    Xml(Vec<XmlRow>),
    Png(Image),
}

pub struct View {
    pub mode: Mode,
    pub text: String,
    pub note: String,
    pub preview: Preview,
}

impl View {
    fn text(mode: Mode, text: impl Into<String>, note: impl Into<String>) -> Self {
        Self {
            mode,
            text: text.into(),
            note: note.into(),
            preview: Preview::Text,
        }
    }
}

pub fn view(reply: &Reply, mode: Mode) -> View {
    if reply.data.is_empty() {
        return View::text(Mode::Text, "Empty response body.", "");
    }
    let mut note = if reply.truncated { LIMIT_NOTE } else { "" };
    match mode {
        Mode::Hex => return hex(&reply.data, note),
        Mode::Base64 => return View::text(mode, STANDARD.encode(&reply.data), note),
        _ => {}
    }
    let (data, clipped) = match decode_entity(reply) {
        Ok(decoded) => decoded,
        Err(error) => {
            return hex(
                &reply.data,
                &format!("{error} Showing the received bytes. {note}"),
            );
        }
    };
    if clipped {
        note = LIMIT_NOTE;
    }
    let content_type = Media::new(reply);
    let detected = detect(&content_type.mime, &data);
    let mode = if mode == Mode::Auto { detected } else { mode };
    if mode == Mode::Hex || mode == Mode::Raw && matches!(detected, Mode::Hex | Mode::Png) {
        return hex(&reply.data, &format!("Binary response body. {note}"));
    }
    if mode == Mode::Png {
        return match (!clipped).then(|| png(&data)).flatten() {
            Some(image) => View {
                mode,
                text: String::new(),
                note: format!("{} × {} px", image.size[0], image.size[1]),
                preview: Preview::Png(image),
            },
            None => hex(
                &reply.data,
                &format!("PNG is incomplete, invalid, or exceeds the size limit. {note}"),
            ),
        };
    }
    let (text, warning) = decode_text(
        &data,
        &content_type.charset,
        mode == Mode::Xml || mode == Mode::Raw && detected == Mode::Xml,
    );
    if matches!(mode, Mode::Text | Mode::Raw) || clipped || !warning.is_empty() {
        let mode = if mode == Mode::Text { mode } else { Mode::Raw };
        return View::text(mode, text, format!("{note} {warning}").trim());
    }
    let preview = match mode {
        Mode::Json => {
            return match pretty_json(&text) {
                Ok(formatted) => View::text(mode, formatted, note),
                Err(error) => fallback(mode, text, error),
            };
        }
        Mode::Lines | Mode::Csv | Mode::Tsv => {
            match table(mode, &text, content_type.column_headers) {
                Ok((table, capped)) => {
                    if capped {
                        note = "Table limited to 500 rows and 64 columns.";
                    }
                    Preview::Table(table)
                }
                Err(error) => return fallback(mode, text, error),
            }
        }
        Mode::Xml => match xml(&text) {
            Ok(rows) => Preview::Xml(rows),
            Err(error) => return fallback(mode, text, error),
        },
        _ => Preview::Text,
    };
    View {
        mode,
        text,
        note: note.into(),
        preview,
    }
}

fn fallback(mode: Mode, text: String, error: String) -> View {
    View::text(
        Mode::Raw,
        text,
        format!("{} · {error} Showing the raw response.", mode.label()),
    )
}

struct Media {
    mime: String,
    charset: String,
    column_headers: bool,
}

impl Media {
    fn new(reply: &Reply) -> Self {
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

fn detect(mime: &str, data: &[u8]) -> Mode {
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

fn decode_entity(reply: &Reply) -> Result<(Vec<u8>, bool), String> {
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

fn decode_text(data: &[u8], charset: &str, xml: bool) -> (String, &'static str) {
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

pub fn pretty_json(text: &str) -> Result<String, String> {
    validate(text).map_err(|error| error.to_string())?;
    let mut depth = 0usize;
    let mut previous = "";
    let mut output = String::new();
    for matched in JSON_TOKEN.find_iter(text) {
        let token = matched.as_str();
        let closed = matches!(token, "}" | "]");
        let opened = matches!(previous, "{" | "[");
        if closed {
            depth -= 1;
        }
        if closed != opened || previous == "," {
            output.push('\n');
            output.extend(std::iter::repeat_n(' ', depth * 2));
        } else if previous == ":" {
            output.push(' ');
        }
        output.push_str(token);
        if output.len() > PREVIEW_LIMIT {
            return Err("Formatted JSON exceeds 512 KiB.".into());
        }
        if matches!(token, "{" | "[") {
            depth += 1;
        }
        previous = token;
    }
    Ok(output)
}

fn table(mode: Mode, text: &str, header: bool) -> Result<(Table, bool), String> {
    let mut rows = Vec::new();
    let mut capped = false;
    if mode == Mode::Lines {
        for (index, value) in text.lines().enumerate() {
            if index >= ROW_LIMIT {
                capped = true;
                break;
            }
            validate(value).map_err(|_| format!("Invalid JSON record on line {}.", index + 1))?;
            rows.push(vec![(index + 1).to_string(), value.into()]);
        }
        return Ok((
            Table {
                columns: vec!["Line".into(), "JSON".into()],
                rows,
            },
            capped,
        ));
    }
    let delimiter = if mode == Mode::Tsv {
        b'\t'
    } else {
        guess_csv_delimiter(text)
    };
    check_csv_quotes(text.as_bytes(), delimiter)?;
    let mut reader = csv::ReaderBuilder::new()
        .flexible(true)
        .has_headers(false)
        .delimiter(delimiter)
        .from_reader(text.as_bytes());
    let mut records = reader.records();
    let heading = if header {
        records
            .next()
            .transpose()
            .map_err(|err| err.to_string())?
            .unwrap_or_default()
    } else {
        csv::StringRecord::new()
    };
    let mut width = heading.len().max(1);
    for record in records {
        if rows.len() == ROW_LIMIT {
            capped = true;
            break;
        }
        let record = record.map_err(|err| err.to_string())?;
        width = width.max(record.len());
        rows.push(
            record
                .iter()
                .take(COLUMN_LIMIT)
                .map(str::to_owned)
                .collect(),
        );
    }
    capped |= width > COLUMN_LIMIT;
    let columns = (0..width.min(COLUMN_LIMIT))
        .map(|index| {
            heading
                .get(index)
                .filter(|value| !value.is_empty())
                .map_or_else(|| format!("Column {}", index + 1), str::to_owned)
        })
        .collect();
    Ok((Table { columns, rows }, capped))
}

fn guess_csv_delimiter(text: &str) -> u8 {
    let mut counts = [0, 0];
    let mut quoted = false;
    for byte in text.bytes() {
        match byte {
            b'"' => quoted = !quoted,
            b',' if !quoted => counts[0] += 1,
            b';' if !quoted => counts[1] += 1,
            b'\n' if !quoted => break,
            _ => {}
        }
    }
    if counts[1] > counts[0] { b';' } else { b',' }
}

fn check_csv_quotes(text: &[u8], delimiter: u8) -> Result<(), String> {
    enum Field {
        Start,
        Quoted,
        AfterQuote,
        Plain,
    }
    let mut state = Field::Start;
    for &byte in text {
        let separator = byte == delimiter || matches!(byte, b'\r' | b'\n');
        state = match state {
            Field::Start if byte == b'"' => Field::Quoted,
            Field::Quoted if byte == b'"' => Field::AfterQuote,
            Field::Quoted => Field::Quoted,
            Field::AfterQuote if byte == b'"' => Field::Quoted,
            _ if separator => Field::Start,
            Field::AfterQuote => return Err("Unexpected character after a quoted field.".into()),
            _ => Field::Plain,
        }
    }
    if matches!(state, Field::Quoted) {
        return Err("Unclosed quoted field.".into());
    }
    Ok(())
}

fn xml(text: &str) -> Result<Vec<XmlRow>, String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 5000,
    };
    let document = roxmltree::Document::parse_with_options(text, options)
        .map_err(|error| error.to_string())?;
    let mut rows = Vec::new();
    let mut indices = std::collections::HashMap::new();
    for node in document
        .descendants()
        .filter(|node| node.is_element() || node.is_text())
    {
        if node.is_text() && node.text().unwrap_or_default().trim().is_empty() {
            continue;
        }
        if rows.len() >= 2000 || node.ancestors().take(81).count() >= 81 {
            return Err("XML exceeds the tree limit of 2,000 nodes or 80 levels.".into());
        }
        let parent = node
            .parent()
            .and_then(|parent| indices.get(&parent.id()))
            .copied();
        let (label, value) = if node.is_element() {
            let tag = node.tag_name();
            let label = qualified(
                node.lookup_prefix(tag.namespace().unwrap_or_default()),
                tag.name(),
            );
            let value = node
                .attributes()
                .map(|attr| {
                    format!(
                        "{}=\"{}\"",
                        qualified(
                            node.lookup_prefix(attr.namespace().unwrap_or_default()),
                            attr.name()
                        ),
                        attr.value()
                    )
                })
                .collect::<Vec<_>>()
                .join("  ");
            (label, value)
        } else {
            ("#text".into(), node.text().unwrap_or_default().into())
        };
        indices.insert(node.id(), rows.len());
        rows.push(XmlRow {
            parent,
            label,
            value,
        });
    }
    Ok(rows)
}

fn qualified(prefix: Option<&str>, name: &str) -> String {
    prefix.map_or_else(|| name.to_owned(), |prefix| format!("{prefix}:{name}"))
}

fn png(data: &[u8]) -> Option<Image> {
    let mut decoder = png::Decoder::new(Cursor::new(data));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().ok()?;
    let (width, height) = reader.info().size();
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > 4_000_000
    {
        return None;
    }
    let mut data = vec![0; reader.output_buffer_size()];
    let info = reader.next_frame(&mut data).ok()?;
    let length = info.buffer_size();
    let rgba = match info.color_type {
        png::ColorType::Rgba => {
            data.truncate(length);
            data
        }
        png::ColorType::Rgb => data[..length]
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data[..length]
            .iter()
            .flat_map(|&p| [p, p, p, 255])
            .collect(),
        png::ColorType::GrayscaleAlpha => data[..length]
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return None,
    };
    Some(Image {
        size: [info.width as usize, info.height as usize],
        rgba,
    })
}

fn hex(data: &[u8], note: &str) -> View {
    let mut output = String::new();
    for (index, block) in data[..data.len().min(HEX_LIMIT)].chunks(16).enumerate() {
        if index != 0 {
            output.push('\n');
        }
        write!(output, "{:08X}  ", index * 16).unwrap();
        for &byte in block {
            write!(output, "{byte:02x} ").unwrap();
        }
        output.extend(std::iter::repeat_n(' ', (16 - block.len()) * 3 + 1));
        output.extend(block.iter().map(|&byte| {
            if (32..127).contains(&byte) {
                byte as char
            } else {
                '.'
            }
        }));
    }
    let note = if data.len() > HEX_LIMIT {
        format!("{note} Hex preview limited to the first 16 KiB.")
    } else {
        note.into()
    };
    View::text(Mode::Hex, output, note.trim())
}
