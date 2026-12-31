use serde::{Deserialize, Serialize};

#[derive(Deserialize, Serialize, Clone, Copy, Default, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum ProxyScheme {
    #[default]
    Http,
    Https,
}

impl ProxyScheme {
    pub fn label(self) -> &'static str {
        match self {
            Self::Http => "HTTP",
            Self::Https => "HTTPS",
        }
    }
}

#[derive(Deserialize, Serialize, Clone, PartialEq, Eq)]
#[serde(default)]
pub struct ProxySettings {
    pub enabled: bool,
    pub scheme: ProxyScheme,
    pub host: String,
    pub port: String,
    pub authenticate: bool,
    pub username: String,
    pub password: String,
    pub bypass: String,
    pub allow_plain_auth: bool,
}

impl Default for ProxySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            scheme: ProxyScheme::Http,
            host: String::new(),
            port: "8080".into(),
            authenticate: false,
            username: String::new(),
            password: String::new(),
            bypass: String::new(),
            allow_plain_auth: false,
        }
    }
}
