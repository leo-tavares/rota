use crate::json_text::validate;

use super::{Mode, Table};

const ROW_LIMIT: usize = 500;
const COLUMN_LIMIT: usize = 64;

pub(super) fn table(mode: Mode, text: &str, header: bool) -> Result<(Table, bool), String> {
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
