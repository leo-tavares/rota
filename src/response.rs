mod entity;
mod image;
mod table;
mod xml;

use std::fmt::Write as _;

use base64::{Engine, engine::general_purpose::STANDARD};

use crate::{
    json_text::{JSON_TOKEN, validate},
    transport::{PREVIEW_LIMIT, Reply},
};

use entity::{Media, decode_entity, decode_text, detect};
use image::png;
use table::table;
use xml::xml;

const HEX_LIMIT: usize = 16 * 1024;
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
