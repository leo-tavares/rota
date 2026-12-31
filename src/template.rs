use std::{collections::HashMap, sync::LazyLock};

use regex::Regex;
use thiserror::Error;

use crate::model::Environment;

pub(crate) static VARIABLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\{\{\s*([^{}]+?)\s*\}\}").unwrap());

const MAX_FIELD: usize = 16 * 1024 * 1024;

#[derive(Debug, Error, PartialEq, Eq)]
pub enum ExpansionError {
    #[error("Duplicate environment variable: {0}")]
    Duplicate(String),
    #[error("Missing variable {environment}: {key}")]
    Missing { environment: String, key: String },
    #[error("Variable reference is circular or nested too deeply: {0}")]
    Cycle(String),
    #[error("Expanded field exceeds 16 MiB. For large bodies, select File.")]
    Large,
}

pub(crate) struct Variables<'a> {
    environment: Option<&'a Environment>,
    values: HashMap<&'a str, &'a str>,
    cache: HashMap<&'a str, String>,
}

impl<'a> Variables<'a> {
    pub fn new(environment: Option<&'a Environment>) -> Result<Self, ExpansionError> {
        let mut values = HashMap::new();
        for row in environment.into_iter().flat_map(|env| &env.variables) {
            let key = row.key.trim();
            if !key.is_empty() && values.insert(key, row.value.as_str()).is_some() {
                return Err(ExpansionError::Duplicate(key.into()));
            }
        }
        Ok(Self {
            environment,
            values,
            cache: HashMap::new(),
        })
    }

    pub fn expand(&mut self, value: &str) -> Result<String, ExpansionError> {
        self.expand_nested(value, &mut Vec::new())
    }

    fn expand_nested(
        &mut self,
        input: &str,
        chain: &mut Vec<&'a str>,
    ) -> Result<String, ExpansionError> {
        let mut expanded = String::new();
        let mut end = 0;
        for capture in VARIABLE.captures_iter(input) {
            let matched = capture.get(0).unwrap();
            let key = capture[1].trim();
            let Some((&name, &value)) = self.values.get_key_value(key) else {
                return Err(ExpansionError::Missing {
                    environment: self
                        .environment
                        .map_or("(no active environment)".into(), |env| {
                            format!("in environment “{}”", env.name)
                        }),
                    key: key.into(),
                });
            };
            if chain.len() >= 50 || chain.contains(&name) {
                return Err(ExpansionError::Cycle(key.into()));
            }
            if !self.cache.contains_key(name) {
                chain.push(name);
                let value = self.expand_nested(value, chain)?;
                chain.pop();
                self.cache.insert(name, value);
            }
            append(&mut expanded, &input[end..matched.start()])?;
            append(&mut expanded, &self.cache[name])?;
            end = matched.end();
        }
        append(&mut expanded, &input[end..])?;
        Ok(expanded)
    }

    pub fn source_position(&self, template: &str, mut expanded_position: usize) -> usize {
        let mut end = 0;
        for capture in VARIABLE.captures_iter(template) {
            let matched = capture.get(0).unwrap();
            let literal_size = matched.start() - end;
            if expanded_position < literal_size {
                return end + expanded_position;
            }
            expanded_position -= literal_size;
            let replacement = self.cache[capture[1].trim()].len();
            if expanded_position < replacement {
                return matched.start();
            }
            expanded_position -= replacement;
            end = matched.end();
        }
        (end + expanded_position).min(template.len())
    }
}

fn append(output: &mut String, text: &str) -> Result<(), ExpansionError> {
    if output.len() + text.len() > MAX_FIELD {
        return Err(ExpansionError::Large);
    }
    output.push_str(text);
    Ok(())
}
