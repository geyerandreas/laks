use std::{env::VarError, num::ParseIntError, str::FromStr};

use laks_common::email_address::EmailAddress;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const DEFAULT_PORT: u16 = 587;
const DEFAULT_AUTHENTICATION: bool = true;
const DEFAULT_TLS: MailTls = MailTls::StartTls;

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    pub provider: MailProviderKind,
    pub host: url::Host,
    pub port: u16,
    pub from: String,
    pub authentication: bool,
    pub tls: MailTls,
    #[serde(skip_serializing)]
    pub username: Option<String>,
    #[serde(skip_serializing)]
    pub password: Option<String>,
    pub region: Option<String>,
    #[serde(skip_serializing)]
    pub api_key: Option<String>,
}

impl std::fmt::Debug for MailSettings {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("MailSettings")
            .field("provider", &self.provider)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("from", &self.from)
            .field("authentication", &self.authentication)
            .field("tls", &self.tls)
            .field("username", &self.username.as_ref().map(|_| "<redacted>"))
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("region", &self.region)
            .field("api_key", &self.api_key.as_ref().map(|_| "<redacted>"))
            .finish()
    }
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            provider: MailProviderKind::default(),
            host: url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST),
            port: DEFAULT_PORT,
            from: String::new(),
            authentication: DEFAULT_AUTHENTICATION,
            tls: DEFAULT_TLS,
            username: None,
            password: None,
            region: None,
            api_key: None,
        }
    }
}

#[derive(Clone)]
pub struct Mail {
    pub provider: MailProvider,
}

#[derive(Clone)]
pub enum MailProvider {
    Smtp(Smtp),
    AwsSesSmtp(Smtp),
    Resend { from: EmailAddress, api_key: String },
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MailProviderKind {
    #[default]
    Smtp,
    Resend,
    AwsSes,
}

#[derive(Clone)]
pub struct Smtp {
    pub host: String,
    pub port: u16,
    pub from: EmailAddress,
    authentication: bool,
    tls: MailTls,
    username: String,
    password: String,
}

impl Mail {
    /// Resolves a configured mail provider and its process environment overrides.
    ///
    /// Environment variables override settings.
    ///
    /// # Errors
    ///
    /// Returns `Ok(None)` when no provider is configured, or an error when a
    /// partial or invalid provider configuration is provided.
    pub fn from_settings(settings: &MailSettings) -> Result<Option<Self>, MailConfigError> {
        Self::from_settings_and_lookup(settings, std::env::var)
    }

    fn from_settings_and_lookup(
        settings: &MailSettings,
        mut lookup: impl FnMut(&'static str) -> Result<String, VarError>,
    ) -> Result<Option<Self>, MailConfigError> {
        match settings.provider {
            MailProviderKind::Smtp => {
                let smtp_host_env = lookup("LAKS_SMTP_HOST");
                let smtp_port_env = lookup("LAKS_SMTP_PORT");
                let smtp_from_env = lookup("LAKS_SMTP_FROM");
                let smtp_username_env = lookup("LAKS_SMTP_USERNAME");
                let smtp_password_env = lookup("LAKS_SMTP_PASSWORD");
                let authentication_env = lookup("LAKS_SMTP_AUTHENTICATION");
                let tls_env = lookup("LAKS_SMTP_TLS");

                let configured = settings.port != DEFAULT_PORT
                    || !settings.from.is_empty()
                    || settings.authentication != DEFAULT_AUTHENTICATION
                    || settings.tls != DEFAULT_TLS
                    || settings.username.is_some()
                    || settings.password.is_some()
                    || [
                        &smtp_host_env,
                        &smtp_port_env,
                        &smtp_from_env,
                        &smtp_username_env,
                        &smtp_password_env,
                        &authentication_env,
                        &tls_env,
                    ]
                    .iter()
                    .any(|value| !matches!(value, Err(VarError::NotPresent)));

                if !configured {
                    return Ok(None);
                }

                let host = read_value(
                    "LAKS_SMTP_HOST",
                    Some(settings.host.to_string()),
                    smtp_host_env,
                )?;
                let port = read_port(settings.port, smtp_port_env)?;
                let from =
                    read_value("LAKS_SMTP_FROM", Some(settings.from.clone()), smtp_from_env)?;
                let authentication = read_bool(
                    settings.authentication,
                    "LAKS_SMTP_AUTHENTICATION",
                    authentication_env,
                )?;
                let tls = read_tls(settings.tls, tls_env)?;
                if authentication {
                    let username = read_value(
                        "LAKS_SMTP_USERNAME",
                        settings.username.clone(),
                        smtp_username_env,
                    )?;
                    let password = read_value(
                        "LAKS_SMTP_PASSWORD",
                        settings.password.clone(),
                        smtp_password_env,
                    )?;
                    Ok(Some(Self {
                        provider: MailProvider::Smtp(Smtp::new(
                            host,
                            port,
                            &from,
                            username,
                            password,
                            authentication,
                            tls,
                        )?),
                    }))
                } else {
                    Ok(Some(Self {
                        provider: MailProvider::Smtp(Smtp::without_auth(host, port, &from, tls)?),
                    }))
                }
            }
            MailProviderKind::Resend => {
                let from = read_value(
                    "LAKS_EMAIL_FROM",
                    Some(settings.from.clone()),
                    lookup("LAKS_EMAIL_FROM"),
                )?;
                let api_key = read_value(
                    "LAKS_RESEND_API_KEY",
                    settings.api_key.clone(),
                    lookup("LAKS_RESEND_API_KEY"),
                )?;
                Ok(Some(Self {
                    provider: MailProvider::Resend {
                        from: from
                            .parse()
                            .map_err(|error| MailConfigError::InvalidFrom { error })?,
                        api_key,
                    },
                }))
            }
            MailProviderKind::AwsSes => {
                let region = read_value(
                    "LAKS_AWS_SES_REGION",
                    settings.region.clone(),
                    lookup("LAKS_AWS_SES_REGION").or_else(|error| {
                        if matches!(error, VarError::NotPresent) {
                            lookup("AWS_REGION")
                        } else {
                            Err(error)
                        }
                    }),
                )?;
                let host = format!("email-smtp.{region}.amazonaws.com");
                url::Host::parse(&host).map_err(|_| MailConfigError::InvalidAwsSesRegion)?;
                let from = read_value(
                    "LAKS_EMAIL_FROM",
                    Some(settings.from.clone()),
                    lookup("LAKS_EMAIL_FROM"),
                )?;
                let username = read_value(
                    "LAKS_AWS_SES_SMTP_USERNAME",
                    settings.username.clone(),
                    lookup("LAKS_AWS_SES_SMTP_USERNAME").or_else(|error| {
                        if matches!(error, VarError::NotPresent) {
                            lookup("LAKS_SMTP_USERNAME")
                        } else {
                            Err(error)
                        }
                    }),
                )?;
                let password = read_value(
                    "LAKS_AWS_SES_SMTP_PASSWORD",
                    settings.password.clone(),
                    lookup("LAKS_AWS_SES_SMTP_PASSWORD").or_else(|error| {
                        if matches!(error, VarError::NotPresent) {
                            lookup("LAKS_SMTP_PASSWORD")
                        } else {
                            Err(error)
                        }
                    }),
                )?;
                let port = read_port(settings.port, lookup("LAKS_SMTP_PORT"))?;
                let tls = read_tls(settings.tls, lookup("LAKS_SMTP_TLS"))?;
                Ok(Some(Self {
                    provider: MailProvider::AwsSesSmtp(Smtp::new(
                        host, port, &from, username, password, true, tls,
                    )?),
                }))
            }
        }
    }
}

impl Smtp {
    fn new(
        host: impl Into<String>,
        port: u16,
        from: &str,
        username: String,
        password: String,
        authentication: bool,
        tls: MailTls,
    ) -> Result<Self, MailConfigError> {
        Ok(Self {
            host: require_value("mail host", host.into())?,
            port,
            from: from
                .parse()
                .map_err(|error| MailConfigError::InvalidFrom { error })?,
            authentication,
            tls,
            username: require_value("mail username", username)?,
            password: require_value("mail password", password)?,
        })
    }

    fn without_auth(
        host: impl Into<String>,
        port: u16,
        from: &str,
        tls: MailTls,
    ) -> Result<Self, MailConfigError> {
        Ok(Self {
            host: require_value("mail host", host.into())?,
            port,
            from: from
                .parse()
                .map_err(|error| MailConfigError::InvalidFrom { error })?,
            authentication: false,
            tls,
            username: String::new(),
            password: String::new(),
        })
    }

    #[must_use]
    pub const fn authentication(&self) -> bool {
        self.authentication
    }

    #[must_use]
    pub const fn tls(&self) -> MailTls {
        self.tls
    }

    #[must_use]
    pub fn username(&self) -> &str {
        &self.username
    }

    #[must_use]
    pub fn password(&self) -> &str {
        &self.password
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MailTls {
    None,
    StartTls,
    Smtps,
}

impl FromStr for MailTls {
    type Err = ParseMailTlsError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "none" => Ok(Self::None),
            "starttls" => Ok(Self::StartTls),
            "smtps" => Ok(Self::Smtps),
            other => Err(ParseMailTlsError(other.to_owned())),
        }
    }
}

#[derive(Debug, Error)]
#[error("expected one of `none`, `starttls`, or `smtps`, got {0:?}")]
pub struct ParseMailTlsError(String);

// ponytail: one resolver covers ordinary settings and optional secrets.
fn read_value(
    name: &'static str,
    fallback: Option<String>,
    value: Result<String, VarError>,
) -> Result<String, MailConfigError> {
    match value {
        Ok(value) => require_value(name, value),
        Err(VarError::NotPresent) => fallback
            .ok_or(MailConfigError::Missing { name })
            .and_then(|value| require_value(name, value)),
        Err(error) => Err(MailConfigError::Unreadable { name, error }),
    }
}

fn require_value(name: &'static str, value: String) -> Result<String, MailConfigError> {
    if value.trim().is_empty() {
        Err(MailConfigError::Empty { name })
    } else {
        Ok(value)
    }
}

fn read_port(fallback: u16, value: Result<String, VarError>) -> Result<u16, MailConfigError> {
    match value {
        Ok(value) if value.trim().is_empty() => Err(MailConfigError::Empty { name: "mail port" }),
        Ok(value) => value
            .parse()
            .map_err(|error| MailConfigError::InvalidPort { value, error }),
        Err(VarError::NotPresent) => Ok(fallback),
        Err(error) => Err(MailConfigError::Unreadable {
            name: "mail port",
            error,
        }),
    }
}

fn read_bool(
    fallback: bool,
    name: &'static str,
    value: Result<String, VarError>,
) -> Result<bool, MailConfigError> {
    match value {
        Ok(value) if value.trim().is_empty() => Err(MailConfigError::Empty { name }),
        Ok(value) => value
            .parse()
            .map_err(|error| MailConfigError::InvalidAuthentication { value, error }),
        Err(VarError::NotPresent) => Ok(fallback),
        Err(error) => Err(MailConfigError::Unreadable { name, error }),
    }
}

fn read_tls(
    fallback: MailTls,
    value: Result<String, VarError>,
) -> Result<MailTls, MailConfigError> {
    match value {
        Ok(value) if value.trim().is_empty() => Err(MailConfigError::Empty { name: "mail tls" }),
        Ok(value) => value
            .parse()
            .map_err(|error| MailConfigError::InvalidTls { value, error }),
        Err(VarError::NotPresent) => Ok(fallback),
        Err(error) => Err(MailConfigError::Unreadable {
            name: "mail tls",
            error,
        }),
    }
}

#[derive(Debug, Error)]
pub enum MailConfigError {
    #[error("{name} is required to send email")]
    Missing { name: &'static str },
    #[error("{name} must not be empty")]
    Empty { name: &'static str },
    #[error("failed to read {name}")]
    Unreadable {
        name: &'static str,
        #[source]
        error: VarError,
    },
    #[error("LAKS_SMTP_PORT must be a valid u16, got {value:?}")]
    InvalidPort {
        value: String,
        #[source]
        error: ParseIntError,
    },
    #[error("LAKS_SMTP_AUTHENTICATION must be a boolean, got {value:?}")]
    InvalidAuthentication {
        value: String,
        #[source]
        error: std::str::ParseBoolError,
    },
    #[error("LAKS_SMTP_TLS must be `none`, `starttls`, or `smtps`, got {value:?}")]
    InvalidTls {
        value: String,
        #[source]
        error: ParseMailTlsError,
    },
    #[error("LAKS_SMTP_FROM must be a valid email address")]
    InvalidFrom {
        #[source]
        error: laks_common::email_address::Error,
    },
    #[error("AWS SES region is invalid")]
    InvalidAwsSesRegion,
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

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{Mail, MailProvider, MailProviderKind, MailSettings};

    fn dummy_settings() -> MailSettings {
        MailSettings {
            provider: MailProviderKind::Smtp,
            host: url::Host::Ipv4(std::net::Ipv4Addr::LOCALHOST),
            port: 2525,
            from: "sender@example.com".to_owned(),
            authentication: true,
            tls: super::MailTls::StartTls,
            username: Some("mailer".to_owned()),
            password: Some("configured-secret".to_owned()),
            region: None,
            api_key: None,
        }
    }

    #[test]
    fn resolves_non_secret_values_from_settings() {
        let values = HashMap::<&str, &str>::new();

        let settings = dummy_settings();
        let mail = Mail::from_settings_and_lookup(&settings, |name| {
            values
                .get(name)
                .map(ToString::to_string)
                .ok_or(std::env::VarError::NotPresent)
        })
        .expect("SMTP settings should resolve")
        .expect("SMTP settings should be configured");

        assert!(matches!(&mail.provider, MailProvider::Smtp(_)));
        if let MailProvider::Smtp(smtp) = mail.provider {
            assert_eq!(smtp.host, "127.0.0.1");
            assert_eq!(smtp.port, 2525);
            assert_eq!(smtp.from.as_ref(), "sender@example.com");
            assert_eq!(smtp.username(), "mailer");
            assert_eq!(smtp.password(), "configured-secret");
        }
    }

    #[test]
    fn environment_overrides_settings() {
        let settings = dummy_settings();
        let values = HashMap::from([
            ("LAKS_SMTP_HOST", "override.example.com"),
            ("LAKS_SMTP_PORT", "465"),
            ("LAKS_SMTP_FROM", "override@example.com"),
            ("LAKS_SMTP_TLS", "smtps"),
            ("LAKS_SMTP_USERNAME", "override-user"),
            ("LAKS_SMTP_PASSWORD", "secret"),
        ]);

        let mail = Mail::from_settings_and_lookup(&settings, |name| {
            values
                .get(name)
                .map(ToString::to_string)
                .ok_or(std::env::VarError::NotPresent)
        })
        .expect("environment overrides should resolve")
        .expect("SMTP settings should be configured");

        assert!(matches!(&mail.provider, MailProvider::Smtp(_)));
        if let MailProvider::Smtp(smtp) = mail.provider {
            assert_eq!(smtp.host, "override.example.com");
            assert_eq!(smtp.port, 465);
            assert_eq!(smtp.from.as_ref(), "override@example.com");
            assert_eq!(smtp.tls(), super::MailTls::Smtps);
            assert_eq!(smtp.username(), "override-user");
            assert_eq!(smtp.password(), "secret");
        }
    }

    #[test]
    fn password_is_not_part_of_serialized_settings() {
        let settings = dummy_settings();
        let serialized = toml::to_string(&settings).expect("settings should serialize");

        assert!(!serialized.contains("configured-secret"));
        assert!(!serialized.contains("password"));
        assert!(!serialized.contains("mailer"));
    }

    #[test]
    fn resolves_resend_provider_and_does_not_serialize_api_key() {
        let settings = MailSettings {
            provider: MailProviderKind::Resend,
            from: "sender@example.com".to_owned(),
            api_key: Some("resend-secret".to_owned()),
            ..MailSettings::default()
        };
        let mail =
            Mail::from_settings_and_lookup(&settings, |_| Err(std::env::VarError::NotPresent))
                .expect("Resend settings should resolve")
                .expect("provider should be configured");

        assert!(matches!(mail.provider, MailProvider::Resend { .. }));
        let serialized = toml::to_string(&settings).expect("settings should serialize");
        assert!(!serialized.contains("resend-secret"));
    }

    #[test]
    fn deserializes_resend_provider_from_settings_toml() {
        let settings: MailSettings = toml::from_str(
            r#"
provider = "resend"
from = "sender@example.com"
api_key = "resend-secret"
"#,
        )
        .expect("Resend provider config should deserialize");
        assert_eq!(settings.provider, MailProviderKind::Resend);
        assert_eq!(settings.api_key.as_deref(), Some("resend-secret"));
    }

    #[test]
    fn resolves_aws_ses_smtp_endpoint() {
        let settings: MailSettings = toml::from_str(
            r#"
provider = "aws_ses"
region = "eu-central-1"
from = "sender@example.com"
username = "ses-smtp-user"
password = "ses-smtp-password"
"#,
        )
        .expect("AWS SES settings should deserialize");
        let mail =
            Mail::from_settings_and_lookup(&settings, |_| Err(std::env::VarError::NotPresent))
                .expect("AWS SES settings should resolve")
                .expect("provider should be configured");

        assert!(matches!(&mail.provider, MailProvider::AwsSesSmtp(_)));
        if let MailProvider::AwsSesSmtp(smtp) = mail.provider {
            assert_eq!(smtp.host, "email-smtp.eu-central-1.amazonaws.com");
            assert_eq!(smtp.username(), "ses-smtp-user");
        }
    }
}
