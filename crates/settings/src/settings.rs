use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    database::DatabaseConfig, local::Local, log::Log, mail::MailSettings, oauth2::OAuth2,
    registry::Registry, setup::Setup,
};

pub const BASE_DIRECTORY: &str = ".laks";

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub database: DatabaseConfig,
    pub registry: Registry,
    pub log: Log,
    pub oauth2: OAuth2,
    pub local: Local,
    pub mail: Option<Toggle<MailSettings>>,
    #[serde(default)]
    pub email_verification: EmailVerificationSettings,
    pub setup: Setup,
}

impl Settings {
    pub fn load() -> Result<Self, Box<dyn std::error::Error>> {
        Self::load_from("config.toml")
    }

    pub fn load_from(path: impl AsRef<Path>) -> Result<Self, Box<dyn std::error::Error>> {
        let cfg: Self = match fs::read_to_string(path) {
            Ok(raw) => toml::from_str(&raw)?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => Self::default(),
            Err(e) => return Err(e.into()),
        };
        Ok(cfg)
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            database: DatabaseConfig::default(),
            registry: Registry::default(),
            log: Log::default(),
            oauth2: OAuth2::default(),
            local: Local::default(),
            mail: None,
            email_verification: EmailVerificationSettings::default(),
            setup: Setup::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EmailVerificationSettings {
    pub expires_minutes: u64,
    pub frontend_base_url: String,
}

impl Default for EmailVerificationSettings {
    fn default() -> Self {
        Self {
            expires_minutes: 1440,
            frontend_base_url: "http://localhost:3000".to_owned(),
        }
    }
}

impl EmailVerificationSettings {
    #[must_use]
    pub fn is_valid(&self) -> bool {
        (15..=1440).contains(&self.expires_minutes)
            && url::Url::parse(&self.frontend_base_url).is_ok()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Toggle<T> {
    pub enabled: Option<bool>,
    #[serde(flatten)]
    pub config: T,
}

impl<T> Toggle<T> {
    pub fn is_enabled(&self) -> bool {
        self.enabled.unwrap_or(true)
    }

    pub fn active(&self) -> Option<&T> {
        self.is_enabled().then_some(&self.config)
    }
}
