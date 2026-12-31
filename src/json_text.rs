use std::sync::LazyLock;

use regex::Regex;

pub(crate) static JSON_TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""(?:[^"\\]|\\.)*"|[{}\[\],:]|[^\s{}\[\],:"]+"#).unwrap());

pub(crate) static TEMPLATE_JSON_TOKEN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#""(?:[^"\\]|\\.)*"|\{\{[^{}]+?\}\}|[{}\[\],:]|[^\s{}\[\],:"]+"#).unwrap()
});

pub(crate) fn validate(text: &str) -> Result<(), serde_json::Error> {
    serde_json::from_str::<serde_json::Value>(text).map(|_| ())
}
