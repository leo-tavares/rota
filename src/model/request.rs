use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Debug, Default, PartialEq, Eq)]
pub struct Pair {
    pub key: String,
    pub value: String,
    pub enabled: bool,
}

impl Pair {
    pub fn new(key: impl Into<String>, value: impl Into<String>) -> Self {
        Self {
            key: key.into(),
            value: value.into(),
            enabled: true,
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
pub enum AuthMode {
    #[default]
    Inherit,
    None,
    Bearer,
    Basic,
}

impl AuthMode {
    pub const ALL: [Self; 4] = [Self::Inherit, Self::None, Self::Bearer, Self::Basic];
    pub fn label(self) -> &'static str {
        match self {
            Self::Inherit => "Inherit from parent",
            Self::None => "No Auth",
            Self::Bearer => "Bearer Token",
            Self::Basic => "Basic Auth",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, Default, PartialEq, Eq)]
pub struct Auth {
    pub mode: AuthMode,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub username: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub password: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub token: String,
}

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum BodyKind {
    #[default]
    None,
    Json,
    Text,
    Form,
    File,
}

impl BodyKind {
    pub const ALL: [Self; 5] = [Self::None, Self::Json, Self::Text, Self::Form, Self::File];
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Json => "JSON",
            Self::Text => "Text",
            Self::Form => "Form URL Encoded",
            Self::File => "File",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    pub url: String,
    pub params: Vec<Pair>,
    pub headers: Vec<Pair>,
    pub body_kind: BodyKind,
    pub body: String,
    pub form: Vec<Pair>,
    pub file: String,
    pub target: String,
}

impl Default for Request {
    fn default() -> Self {
        Self {
            method: "GET".into(),
            url: String::new(),
            params: Vec::new(),
            headers: Vec::new(),
            body_kind: BodyKind::None,
            body: String::new(),
            form: Vec::new(),
            file: String::new(),
            target: String::new(),
        }
    }
}
