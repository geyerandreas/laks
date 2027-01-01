use std::{fs, io, path::Path};

use crate::proxy::Proxy;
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
    pub proxy: Option<Toggle<Proxy>>,
}

#[cfg(test)]
mod tests {
    use super::{MailSettings, Settings, Toggle};
    use crate::mail::MailProviderKind;
    use std::io::Write;
    use tempfile::NamedTempFile;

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

    #[test]
    fn load_from_missing_file_falls_back_to_defaults() {
        let config = Settings::load_from("this/path/definitely-does-not-exist.toml")
            .expect("a missing config file must fall back to defaults, not error");
        assert!(config.mail.is_none());
        assert_eq!(
            config.registry.data_directory,
            Settings::default().registry.data_directory
        );
    }

    #[test]
    fn load_from_valid_file_parses_configured_values() -> Result<(), Box<dyn std::error::Error>> {
        let mut defaults = toml::value::Table::new();
        let Settings {
            database,
            registry,
            log,
            oauth2,
            local,
            mail: _,
            email_verification,
            setup,
            proxy,
        } = Settings::default();
        defaults.insert("database".to_owned(), toml::Value::try_from(database)?);
        defaults.insert("registry".to_owned(), toml::Value::try_from(registry)?);
        defaults.insert("log".to_owned(), toml::Value::try_from(log)?);
        defaults.insert("oauth2".to_owned(), toml::Value::try_from(oauth2)?);
        defaults.insert("local".to_owned(), toml::Value::try_from(local)?);
        defaults.insert(
            "email_verification".to_owned(),
            toml::Value::try_from(email_verification)?,
        );
        defaults.insert("setup".to_owned(), toml::Value::try_from(setup)?);
        defaults.insert("proxy".to_owned(), toml::Value::try_from(proxy)?);
        let toml_text = toml::to_string_pretty(&defaults)?;

        let mut file = NamedTempFile::new()?;
        file.write_all(toml_text.as_bytes())?;

        let loaded = Settings::load_from(file.path())?;
        assert!(loaded.mail.is_none());
        assert_eq!(
            loaded.registry.data_directory,
            Settings::default().registry.data_directory
        );
        Ok(())
    }

    #[test]
    fn load_from_malformed_toml_is_an_error() -> Result<(), Box<dyn std::error::Error>> {
        let mut file = NamedTempFile::new()?;
        file.write_all(b"this is not : valid [ toml")?;

        let result = Settings::load_from(file.path());
        assert!(
            result.is_err(),
            "a present but malformed config file must not silently fall back to defaults"
        );
        Ok(())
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
            proxy: None,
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
