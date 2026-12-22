use std::{env::VarError, num::ParseIntError, str::FromStr};

use laks_common::email_address::EmailAddress;
use serde::{Deserialize, Serialize};
use thiserror::Error;

const DEFAULT_PORT: u16 = 587;
const DEFAULT_AUTHENTICATION: bool = true;
const DEFAULT_TLS: MailTls = MailTls::StartTls;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct MailSettings {
    pub host: String,
    pub port: u16,
    pub from: String,
    pub authentication: bool,
    pub tls: MailTls,
    pub username: String,
    #[serde(skip_serializing)]
    pub password: Option<String>,
}

impl Default for MailSettings {
    fn default() -> Self {
        Self {
            host: String::new(),
            port: DEFAULT_PORT,
            from: String::new(),
            authentication: DEFAULT_AUTHENTICATION,
            tls: DEFAULT_TLS,
            username: String::new(),
            password: None,
        }
    }
}

#[derive(Clone)]
pub struct Mail {
    pub smtp: Smtp,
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
    /// Resolves optional SMTP configuration from settings and the process environment.
    ///
    /// Environment variables override settings.
    ///
    /// # Errors
    ///
    /// Returns `Ok(None)` when no SMTP values are configured, or an error when
    /// a partial or invalid configuration is provided.
    pub fn from_settings(settings: &MailSettings) -> Result<Option<Self>, MailConfigError> {
        Self::from_settings_and_lookup(settings, std::env::var)
    }

    /// Creates an SMTP configuration for callers that provide values directly.
    ///
    /// # Errors
    ///
    /// Returns an error when any required value is empty or the sender address
    /// is invalid.
    pub fn new(
        host: impl Into<String>,
        port: u16,
        from: &str,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Result<Self, MailConfigError> {
        Ok(Self {
            smtp: Smtp {
                host: require_value("LAKS_SMTP_HOST", host.into())?,
                port,
                from: from
                    .parse()
                    .map_err(|error| MailConfigError::InvalidFrom { error })?,
                authentication: true,
                tls: DEFAULT_TLS,
                username: require_value("LAKS_SMTP_USERNAME", username.into())?,
                password: require_value("LAKS_SMTP_PASSWORD", password.into())?,
            },
        })
    }

    fn from_settings_and_lookup(
        settings: &MailSettings,
        mut lookup: impl FnMut(&'static str) -> Result<String, VarError>,
    ) -> Result<Option<Self>, MailConfigError> {
        let host_env = lookup("LAKS_SMTP_HOST");
        let port_env = lookup("LAKS_SMTP_PORT");
        let from_env = lookup("LAKS_SMTP_FROM");
        let username_env = lookup("LAKS_SMTP_USERNAME");
        let password_env = lookup("LAKS_SMTP_PASSWORD");
        let authentication_env = lookup("LAKS_SMTP_AUTHENTICATION");
        let tls_env = lookup("LAKS_SMTP_TLS");

        let configured = !settings.host.is_empty()
            || settings.port != DEFAULT_PORT
            || !settings.from.is_empty()
            || settings.authentication != DEFAULT_AUTHENTICATION
            || settings.tls != DEFAULT_TLS
            || !settings.username.is_empty()
            || settings.password.is_some()
            || [
                &host_env,
                &port_env,
                &from_env,
                &username_env,
                &password_env,
                &authentication_env,
                &tls_env,
            ]
            .iter()
            .any(|value| !matches!(value, Err(VarError::NotPresent)));

        if !configured {
            return Ok(None);
        }

        let host = read_value("LAKS_SMTP_HOST", Some(settings.host.clone()), host_env)?;
        let port = match port_env {
            Ok(value) if value.trim().is_empty() => {
                return Err(MailConfigError::Empty {
                    name: "LAKS_SMTP_PORT",
                });
            }
            Ok(value) => value
                .parse()
                .map_err(|error| MailConfigError::InvalidPort { value, error })?,
            Err(VarError::NotPresent) => settings.port,
            Err(error) => {
                return Err(MailConfigError::Unreadable {
                    name: "LAKS_SMTP_PORT",
                    error,
                });
            }
        };
        let from = read_value("LAKS_SMTP_FROM", Some(settings.from.clone()), from_env)?;
        let authentication = match authentication_env {
            Ok(value) if value.trim().is_empty() => {
                return Err(MailConfigError::Empty {
                    name: "LAKS_SMTP_AUTHENTICATION",
                });
            }
            Ok(value) => value
                .parse()
                .map_err(|error| MailConfigError::InvalidAuthentication { value, error })?,
            Err(VarError::NotPresent) => settings.authentication,
            Err(error) => {
                return Err(MailConfigError::Unreadable {
                    name: "LAKS_SMTP_AUTHENTICATION",
                    error,
                });
            }
        };
        let tls = match tls_env {
            Ok(value) if value.trim().is_empty() => {
                return Err(MailConfigError::Empty {
                    name: "LAKS_SMTP_TLS",
                });
            }
            Ok(value) => value
                .parse()
                .map_err(|error| MailConfigError::InvalidTls { value, error })?,
            Err(VarError::NotPresent) => settings.tls,
            Err(error) => {
                return Err(MailConfigError::Unreadable {
                    name: "LAKS_SMTP_TLS",
                    error,
                });
            }
        };

        if authentication {
            let username = read_value(
                "LAKS_SMTP_USERNAME",
                Some(settings.username.clone()),
                username_env,
            )?;
            let password = read_value(
                "LAKS_SMTP_PASSWORD",
                settings.password.clone(),
                password_env,
            )?;

            let mut mail = Self::new(host, port, &from, username, password)?;
            mail.smtp.tls = tls;
            Ok(Some(mail))
        } else {
            Ok(Some(Self {
                smtp: Smtp {
                    host: require_value("LAKS_SMTP_HOST", host)?,
                    port,
                    from: from
                        .parse()
                        .map_err(|error| MailConfigError::InvalidFrom { error })?,
                    authentication: false,
                    tls,
                    username: String::new(),
                    password: String::new(),
                },
            }))
        }
    }
}

impl Smtp {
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
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::{Mail, MailSettings};

    #[test]
    fn resolves_non_secret_values_from_settings() {
        let settings = MailSettings {
            host: "smtp.example.com".to_owned(),
            port: 2525,
            from: "sender@example.com".to_owned(),
            authentication: true,
            tls: super::MailTls::StartTls,
            username: "mailer".to_owned(),
            password: Some("configured-secret".to_owned()),
        };
        let values = HashMap::<&str, &str>::new();

        let mail = Mail::from_settings_and_lookup(&settings, |name| {
            values
                .get(name)
                .map(ToString::to_string)
                .ok_or(std::env::VarError::NotPresent)
        })
        .expect("SMTP settings should resolve")
        .expect("SMTP settings should be configured");

        assert_eq!(mail.smtp.host, "smtp.example.com");
        assert_eq!(mail.smtp.port, 2525);
        assert_eq!(mail.smtp.from.as_ref(), "sender@example.com");
        assert_eq!(mail.smtp.username(), "mailer");
        assert_eq!(mail.smtp.password(), "configured-secret");
    }

    #[test]
    fn environment_overrides_settings() {
        let settings = MailSettings {
            host: "configured.example.com".to_owned(),
            port: 25,
            from: "configured@example.com".to_owned(),
            authentication: true,
            tls: super::MailTls::StartTls,
            username: "configured-user".to_owned(),
            password: Some("configured-secret".to_owned()),
        };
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

        assert_eq!(mail.smtp.host, "override.example.com");
        assert_eq!(mail.smtp.port, 465);
        assert_eq!(mail.smtp.from.as_ref(), "override@example.com");
        assert_eq!(mail.smtp.tls(), super::MailTls::Smtps);
        assert_eq!(mail.smtp.username(), "override-user");
        assert_eq!(mail.smtp.password(), "secret");
    }

    #[test]
    fn missing_smtp_settings_are_optional() {
        let settings = MailSettings::default();

        let mail =
            Mail::from_settings_and_lookup(&settings, |_| Err(std::env::VarError::NotPresent))
                .expect("missing SMTP settings should be accepted");

        assert!(mail.is_none());
    }

    #[test]
    fn resolves_unauthenticated_smtp_without_credentials() {
        let settings = MailSettings {
            host: "127.0.0.1".to_owned(),
            port: 1025,
            from: "sender@example.com".to_owned(),
            authentication: false,
            tls: super::MailTls::None,
            ..MailSettings::default()
        };

        let mail =
            Mail::from_settings_and_lookup(&settings, |_| Err(std::env::VarError::NotPresent))
                .expect("unauthenticated SMTP should resolve")
                .expect("SMTP settings should be configured");

        assert!(!mail.smtp.authentication());
    }

    #[test]
    fn partial_smtp_settings_are_rejected() {
        let settings = MailSettings {
            host: "smtp.example.com".to_owned(),
            ..MailSettings::default()
        };

        assert!(matches!(
            Mail::from_settings_and_lookup(&settings, |_| Err(std::env::VarError::NotPresent)),
            Err(super::MailConfigError::Empty {
                name: "LAKS_SMTP_FROM"
            })
        ));
    }

    #[test]
    fn password_is_not_part_of_serialized_settings() {
        let settings = MailSettings {
            password: Some("configured-secret".to_owned()),
            ..MailSettings::default()
        };
        let serialized = toml::to_string(&settings).expect("settings should serialize");

        assert!(!serialized.contains("configured-secret"));
        assert!(!serialized.contains("password"));
    }
}
