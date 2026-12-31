use std::{io::Write, time::Duration};

use flate2::{
    Compression,
    write::{GzEncoder, ZlibEncoder},
};
use rota::{
    response::{Mode, Preview, view},
    transport::{PREVIEW_LIMIT, Reply},
};

fn reply(content_type: &str, bytes: impl Into<Vec<u8>>) -> Reply {
    Reply {
        status: 200,
        reason: "OK".into(),
        headers: vec![("Content-Type".into(), content_type.into())],
        data: bytes.into(),
        elapsed: Duration::ZERO,
        truncated: false,
    }
}

#[test]
fn formats_json_without_losing_duplicate_keys_escapes_or_numbers() {
    let raw = r#"{"n":-0,"n":1.000e+900,"x":"\u00e1","empty":[]}"#;
    let parsed = view(&reply("application/problem+json", raw), Mode::Auto);
    assert_eq!(parsed.mode, Mode::Json);
    assert_eq!(parsed.text.matches("\"n\"").count(), 2);
    assert!(
        parsed.text.contains("-0")
            && parsed.text.contains("1.000e+900")
            && parsed.text.contains(r#""\u00e1""#)
    );
    assert_eq!(
        view(&reply("application/json", "{invalid"), Mode::Auto).mode,
        Mode::Raw
    );
    assert_eq!(
        view(&reply("text/html", "<script>alert(1)</script>"), Mode::Auto).mode,
        Mode::Text
    );
    assert_eq!(
        view(&reply("application/problem+json", raw), Mode::Raw).text,
        raw
    );
}

#[test]
fn table_modes_keep_quoted_fields_and_optional_headings() {
    let raw = "id;name\r\n1;\"Ana; M.\"\r\n2;\"with\r\nline break\"\r\n";
    let result = view(
        &reply("text/csv; charset=utf-8; header=present", raw),
        Mode::Auto,
    );
    let Preview::Table(table) = result.preview else {
        panic!("Expected CSV.");
    };
    assert_eq!(table.columns, ["id", "name"]);
    assert_eq!(table.rows[0], ["1", "Ana; M."]);
    assert_eq!(table.rows[1][1], "with\r\nline break");
    assert_eq!(result.text, raw);
    let tsv = view(&reply("text/tab-separated-values", "a\tb\n"), Mode::Auto);
    let Preview::Table(table) = tsv.preview else {
        panic!("Expected TSV.");
    };
    assert_eq!(table.columns, ["Column 1", "Column 2"]);
    assert_eq!(table.rows[0], ["a", "b"]);
    let lines = view(
        &reply("application/x-ndjson", "{\"x\":1}\n{\"x\":2}\n"),
        Mode::Auto,
    );
    let Preview::Table(table) = lines.preview else {
        panic!("Expected JSON Lines.");
    };
    assert_eq!(table.rows[1], ["2", "{\"x\":2}"]);
    assert_eq!(
        view(&reply("text/csv", "\"unterminated"), Mode::Auto).mode,
        Mode::Raw
    );
    assert_eq!(
        view(&reply("application/x-ndjson", "{}\ninvalid"), Mode::Auto).mode,
        Mode::Raw
    );
}

#[test]
fn xml_provides_parent_links_and_rejects_a_dtd() {
    let body = r#"<r xmlns:x="urn:example"><x:child id="22">value</x:child><last/></r>"#;
    let result = view(&reply("application/atom+xml", body), Mode::Auto);
    let Preview::Xml(rows) = result.preview else {
        panic!("Expected XML.");
    };
    assert_eq!(rows[1].label, "x:child");
    assert_eq!(rows[1].parent, Some(0));
    assert_eq!(rows[1].value, "id=\"22\"");
    assert_eq!(rows[2].value, "value");
    assert_eq!(rows[2].parent, Some(1));
    assert_eq!(
        view(
            &reply("application/xml", "<!DOCTYPE xml><xml/>"),
            Mode::Auto
        )
        .mode,
        Mode::Raw
    );
}

#[test]
fn content_decoding_is_bounded_and_binary_modes_use_received_bytes() {
    let mut gzip = GzEncoder::new(Vec::new(), Compression::default());
    gzip.write_all(br#"{"ok":true}"#).unwrap();
    let data = gzip.finish().unwrap();
    let mut source = reply("application/json", data);
    source
        .headers
        .push(("Content-Encoding".into(), "gzip".into()));
    assert_eq!(view(&source, Mode::Auto).text, "{\n  \"ok\": true\n}");
    assert!(view(&source, Mode::Hex).text.contains("1f 8b"));
    assert!(view(&source, Mode::Base64).text.starts_with("H4sI"));
    source.data.truncate(10);
    assert_eq!(view(&source, Mode::Auto).mode, Mode::Hex);

    let mut deflate = ZlibEncoder::new(Vec::new(), Compression::default());
    deflate.write_all(&vec![b'a'; PREVIEW_LIMIT + 14]).unwrap();
    let mut source = reply("text/plain", deflate.finish().unwrap());
    source
        .headers
        .push(("Content-Encoding".into(), "deflate".into()));
    let output = view(&source, Mode::Auto);
    assert_eq!(output.text.len(), PREVIEW_LIMIT);
    assert!(output.note.contains("512 KiB"));
    assert_eq!(
        view(
            &reply("text/plain; charset=iso-8859-1", b"\xe1".to_vec()),
            Mode::Auto
        )
        .text,
        "á"
    );
}

#[test]
fn png_is_decoded_with_dimension_limits_and_raw_bytes_available() {
    let mut data = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut data, 1, 1);
        encoder.set_color(png::ColorType::Rgba);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(&[1, 2, 3, 255]).unwrap();
    }
    let source = reply("image/png", data);
    let result = view(&source, Mode::Auto);
    let Preview::Png(image) = result.preview else {
        panic!("Expected PNG.");
    };
    assert_eq!(image.size, [1, 1]);
    assert_eq!(image.rgba, [1, 2, 3, 255]);
    assert_eq!(view(&source, Mode::Raw).mode, Mode::Hex);
}
