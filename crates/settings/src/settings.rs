use std::{fs, io, path::Path};

use serde::{Deserialize, Serialize};

use crate::{
    database::DatabaseConfig,
    local::Local,
    log::Log,
    mail::{EmailVerificationSettings, MailSettings},
    oauth2::OAuth2,
    registry::Registry,
    setup::Setup,
};

pub const BASE_DIRECTORY: &str = ".laks";

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub database: DatabaseConfig,
    pub registry: Registry,
    pub log: Log,
    pub oauth2: OAuth2,
    pub local: Local,
    /// Optional mail transport configuration; `provider` selects SMTP, Resend, or AWS SES SMTP.
    pub mail: Option<Toggle<MailSettings>>,
    #[serde(default)]
    pub email_verification: EmailVerificationSettings,
    pub setup: Setup,
}

#[cfg(test)]
mod tests {
    use super::{MailSettings, Toggle};
    use crate::mail::MailProviderKind;

    #[test]
    fn mail_provider_can_be_selected_in_flattened_settings() {
        let mail: Toggle<MailSettings> = toml::from_str(
            r#"
enabled = true
provider = "resend"
from = "notifications@example.com"
api_key = "resend-test-key"
"#,
        )
        .expect("mail settings should deserialize");

        assert!(mail.is_enabled());
        assert_eq!(mail.config.provider, MailProviderKind::Resend);
        assert_eq!(mail.config.api_key.as_deref(), Some("resend-test-key"));
    }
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
