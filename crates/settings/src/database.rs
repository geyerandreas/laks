use crate::settings::BASE_DIRECTORY;
use serde::{Deserialize, Serialize};
use sqlx::{
    PgPool, SqlitePool,
    postgres::{PgConnectOptions, PgPoolOptions, PgSslMode},
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use std::{
    env::VarError,
    num::ParseIntError,
    path::{Path, PathBuf},
};
use thiserror::Error;

/// Environment variable that selects the active backend, overriding whatever
/// `[database].type` a config file declares. Values: `sqlite` or `postgres`.
pub const DATABASE_TYPE_ENV: &str = "LAKS_DATABASE_TYPE";
pub const SQLITE_PATH_ENV: &str = "LAKS_SQLITE_PATH";
pub const POSTGRES_HOST_ENV: &str = "LAKS_POSTGRES_HOST";
pub const POSTGRES_PORT_ENV: &str = "LAKS_POSTGRES_PORT";
pub const POSTGRES_DATABASE_ENV: &str = "LAKS_POSTGRES_DATABASE";
pub const POSTGRES_USER_ENV: &str = "LAKS_POSTGRES_USER";
pub const POSTGRES_PASSWORD_ENV: &str = "LAKS_POSTGRES_PASSWORD";
pub const POSTGRES_SSLMODE_ENV: &str = "LAKS_POSTGRES_SSLMODE";

const DEFAULT_POSTGRES_PORT: u16 = 5432;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DatabaseBackendKind {
    Sqlite,
    Postgres,
}

impl DatabaseBackendKind {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Sqlite => "sqlite",
            Self::Postgres => "postgres",
        }
    }
}

impl std::str::FromStr for DatabaseBackendKind {
    type Err = DatabaseConfigError;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "sqlite" => Ok(Self::Sqlite),
            "postgres" => Ok(Self::Postgres),
            other => Err(DatabaseConfigError::InvalidBackend {
                value: other.to_owned(),
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DatabaseConfig {
    Sqlite(SqliteConfig),
    Postgres(PostgresConfig),
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self::Sqlite(SqliteConfig::default())
    }
}

impl DatabaseConfig {
    #[must_use]
    pub const fn kind(&self) -> DatabaseBackendKind {
        match self {
            Self::Sqlite(_) => DatabaseBackendKind::Sqlite,
            Self::Postgres(_) => DatabaseBackendKind::Postgres,
        }
    }

    /// Validates this configuration without connecting to a database.
    ///
    /// # Errors
    /// Returns an error describing the first invalid field encountered.
    pub fn validate(&self) -> Result<(), DatabaseConfigError> {
        match self {
            Self::Sqlite(cfg) => {
                if cfg.path.as_os_str().is_empty() {
                    return Err(DatabaseConfigError::Empty {
                        name: "sqlite path",
                    });
                }
                Ok(())
            }
            Self::Postgres(cfg) => {
                require_value("postgres host", &cfg.host)?;
                require_value("postgres database", &cfg.database)?;
                require_value("postgres user", &cfg.user)?;
                if cfg.port == 0 {
                    return Err(DatabaseConfigError::Empty {
                        name: "postgres port",
                    });
                }
                Ok(())
            }
        }
    }

    /// Resolves the effective database configuration, applying process
    /// environment overrides on top of this (TOML-sourced) configuration.
    ///
    /// Precedence is ENV > TOML (`self`) > built-in defaults: an unset
    /// environment variable keeps whatever this config already has (which is
    /// itself either a value from the config file or that field's default).
    /// `LAKS_DATABASE_TYPE`, if set, switches the active backend outright; in
    /// that case per-field values fall back to that backend's defaults
    /// rather than values left over from the other (previously configured)
    /// backend.
    ///
    /// # Errors
    /// Returns an error if an environment variable is set but unreadable
    /// (not valid Unicode), empty, or fails to parse into the expected type.
    pub fn resolve_env(&self) -> Result<(Self, DatabaseEnvOverrides), DatabaseConfigError> {
        self.resolve_with_lookup(std::env::var)
    }

    fn resolve_with_lookup(
        &self,
        mut lookup: impl FnMut(&'static str) -> Result<String, VarError>,
    ) -> Result<(Self, DatabaseEnvOverrides), DatabaseConfigError> {
        let backend_env = lookup(DATABASE_TYPE_ENV);
        let backend_overridden = !matches!(backend_env, Err(VarError::NotPresent));
        let selected_backend = match backend_env {
            Ok(value) => Some(value.parse::<DatabaseBackendKind>().map_err(|_| {
                DatabaseConfigError::InvalidBackend {
                    value: value.clone(),
                }
            })?),
            Err(VarError::NotPresent) => None,
            Err(error) => {
                return Err(DatabaseConfigError::Unreadable {
                    name: DATABASE_TYPE_ENV,
                    error,
                });
            }
        };
        let backend = selected_backend.unwrap_or_else(|| self.kind());

        match backend {
            DatabaseBackendKind::Sqlite => {
                let base = match self {
                    Self::Sqlite(cfg) => cfg.clone(),
                    Self::Postgres(_) => SqliteConfig::default(),
                };
                let path_env = lookup(SQLITE_PATH_ENV);
                let path_overridden = !matches!(path_env, Err(VarError::NotPresent));
                let path = match path_env {
                    Ok(value) if value.trim().is_empty() => {
                        return Err(DatabaseConfigError::Empty {
                            name: SQLITE_PATH_ENV,
                        });
                    }
                    Ok(value) => PathBuf::from(value),
                    Err(VarError::NotPresent) => base.path,
                    Err(error) => {
                        return Err(DatabaseConfigError::Unreadable {
                            name: SQLITE_PATH_ENV,
                            error,
                        });
                    }
                };
                Ok((
                    Self::Sqlite(SqliteConfig { path }),
                    DatabaseEnvOverrides {
                        backend: backend_overridden,
                        path: path_overridden,
                        ..DatabaseEnvOverrides::default()
                    },
                ))
            }
            DatabaseBackendKind::Postgres => {
                let base = match self {
                    Self::Postgres(cfg) => cfg.clone(),
                    Self::Sqlite(_) => PostgresConfig::default(),
                };

                let (host, host_overridden) =
                    read_string_env(POSTGRES_HOST_ENV, base.host, lookup(POSTGRES_HOST_ENV))?;
                let (port, port_overridden) =
                    read_port_env(POSTGRES_PORT_ENV, base.port, lookup(POSTGRES_PORT_ENV))?;
                let (database, database_overridden) = read_string_env(
                    POSTGRES_DATABASE_ENV,
                    base.database,
                    lookup(POSTGRES_DATABASE_ENV),
                )?;
                let (user, user_overridden) =
                    read_string_env(POSTGRES_USER_ENV, base.user, lookup(POSTGRES_USER_ENV))?;
                let password_env = lookup(POSTGRES_PASSWORD_ENV);
                let password_overridden = !matches!(password_env, Err(VarError::NotPresent));
                let password = match password_env {
                    Ok(value) if value.trim().is_empty() => {
                        return Err(DatabaseConfigError::Empty {
                            name: POSTGRES_PASSWORD_ENV,
                        });
                    }
                    Ok(value) => Some(value),
                    Err(VarError::NotPresent) => base.password,
                    Err(error) => {
                        return Err(DatabaseConfigError::Unreadable {
                            name: POSTGRES_PASSWORD_ENV,
                            error,
                        });
                    }
                };
                let sslmode_env = lookup(POSTGRES_SSLMODE_ENV);
                let sslmode_overridden = !matches!(sslmode_env, Err(VarError::NotPresent));
                let sslmode = match sslmode_env {
                    Ok(value) => value.parse::<PostgresSslMode>().map_err(|()| {
                        DatabaseConfigError::InvalidSslMode {
                            value: value.clone(),
                        }
                    })?,
                    Err(VarError::NotPresent) => base.sslmode,
                    Err(error) => {
                        return Err(DatabaseConfigError::Unreadable {
                            name: POSTGRES_SSLMODE_ENV,
                            error,
                        });
                    }
                };

                Ok((
                    Self::Postgres(PostgresConfig {
                        host,
                        port,
                        database,
                        user,
                        password,
                        sslmode,
                    }),
                    DatabaseEnvOverrides {
                        backend: backend_overridden,
                        host: host_overridden,
                        port: port_overridden,
                        database: database_overridden,
                        user: user_overridden,
                        password: password_overridden,
                        sslmode: sslmode_overridden,
                        ..DatabaseEnvOverrides::default()
                    },
                ))
            }
        }
    }
}

fn read_string_env(
    name: &'static str,
    fallback: String,
    value: Result<String, VarError>,
) -> Result<(String, bool), DatabaseConfigError> {
    match value {
        Ok(value) => {
            require_value(name, &value)?;
            Ok((value, true))
        }
        Err(VarError::NotPresent) => Ok((fallback, false)),
        Err(error) => Err(DatabaseConfigError::Unreadable { name, error }),
    }
}

fn read_port_env(
    name: &'static str,
    fallback: u16,
    value: Result<String, VarError>,
) -> Result<(u16, bool), DatabaseConfigError> {
    match value {
        Ok(value) if value.trim().is_empty() => Err(DatabaseConfigError::Empty { name }),
        Ok(value) => value
            .parse::<u16>()
            .map(|port| (port, true))
            .map_err(|error| DatabaseConfigError::InvalidPort { value, error }),
        Err(VarError::NotPresent) => Ok((fallback, false)),
        Err(error) => Err(DatabaseConfigError::Unreadable { name, error }),
    }
}

fn require_value(name: &'static str, value: &str) -> Result<(), DatabaseConfigError> {
    if value.trim().is_empty() {
        Err(DatabaseConfigError::Empty { name })
    } else {
        Ok(())
    }
}

/// Indicates, per database-config field, whether its *effective* value came
/// from a process environment variable rather than the config file/defaults
/// (as resolved by [`DatabaseConfig::resolve_env`]). Used by the settings API
/// so operators can see which fields they cannot change by editing the
/// config file alone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseEnvOverrides {
    pub backend: bool,
    pub path: bool,
    pub host: bool,
    pub port: bool,
    pub database: bool,
    pub user: bool,
    pub password: bool,
    pub sslmode: bool,
}

impl DatabaseEnvOverrides {
    #[must_use]
    pub const fn any(&self) -> bool {
        self.backend
            || self.path
            || self.host
            || self.port
            || self.database
            || self.user
            || self.password
            || self.sslmode
    }
}

#[derive(Debug, Error)]
pub enum DatabaseConfigError {
    #[error("{name} must not be empty")]
    Empty { name: &'static str },
    #[error("failed to read {name}")]
    Unreadable {
        name: &'static str,
        #[source]
        error: VarError,
    },
    #[error("{DATABASE_TYPE_ENV} must be `sqlite` or `postgres`, got {value:?}")]
    InvalidBackend { value: String },
    #[error("{POSTGRES_PORT_ENV} must be a valid port number, got {value:?}")]
    InvalidPort {
        value: String,
        #[source]
        error: ParseIntError,
    },
    #[error(
        "{POSTGRES_SSLMODE_ENV} must be one of `disable`, `allow`, `prefer`, `require`, \
         `verify-ca`, or `verify-full`, got {value:?}"
    )]
    InvalidSslMode { value: String },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SqliteConfig {
    pub path: PathBuf,
}

impl Default for SqliteConfig {
    fn default() -> Self {
        Self::with_base_directory(BASE_DIRECTORY)
    }
}

impl SqliteConfig {
    pub fn with_base_directory(base_directory: impl AsRef<Path>) -> Self {
        let mut path = base_directory.as_ref().to_path_buf();

        if path.is_relative() && !path.starts_with(".") {
            path = Path::new(".").join(path);
        }
        path.push("laks.sqlite");

        Self { path }
    }

    pub fn connection_string(&self) -> String {
        let path_str = self.path.to_string_lossy().replace('\\', "/");
        format!("sqlite://{path_str}?mode=rwc")
    }
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PostgresConfig {
    pub host: String,
    pub port: u16,
    pub database: String,
    pub user: String,
    /// Never serialized back out (matches `MailSettings`'s secret-masking
    /// convention): a password is readable from a config file but never
    /// echoed back by `config show`/`config init` or the settings API.
    #[serde(skip_serializing)]
    pub password: Option<String>,
    pub sslmode: PostgresSslMode,
}

impl std::fmt::Debug for PostgresConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("PostgresConfig")
            .field("host", &self.host)
            .field("port", &self.port)
            .field("database", &self.database)
            .field("user", &self.user)
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("sslmode", &self.sslmode)
            .finish()
    }
}

impl Default for PostgresConfig {
    fn default() -> Self {
        Self {
            host: "localhost".to_owned(),
            port: DEFAULT_POSTGRES_PORT,
            database: "laks".to_owned(),
            user: "laks".to_owned(),
            password: None,
            sslmode: PostgresSslMode::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum PostgresSslMode {
    Disable,
    Allow,
    #[default]
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl std::str::FromStr for PostgresSslMode {
    type Err = ();

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        match value {
            "disable" => Ok(Self::Disable),
            "allow" => Ok(Self::Allow),
            "prefer" => Ok(Self::Prefer),
            "require" => Ok(Self::Require),
            "verify-ca" => Ok(Self::VerifyCa),
            "verify-full" => Ok(Self::VerifyFull),
            _ => Err(()),
        }
    }
}

impl From<PostgresSslMode> for PgSslMode {
    fn from(value: PostgresSslMode) -> Self {
        match value {
            PostgresSslMode::Disable => Self::Disable,
            PostgresSslMode::Allow => Self::Allow,
            PostgresSslMode::Prefer => Self::Prefer,
            PostgresSslMode::Require => Self::Require,
            PostgresSslMode::VerifyCa => Self::VerifyCa,
            PostgresSslMode::VerifyFull => Self::VerifyFull,
        }
    }
}

#[derive(Debug, Clone)]
pub enum DbPool {
    Sqlite(SqlitePool),
    Postgres(PgPool),
}

impl DatabaseConfig {
    pub async fn connect(&self) -> Result<DbPool, sqlx::Error> {
        match self {
            DatabaseConfig::Sqlite(cfg) => {
                let options = SqliteConnectOptions::new()
                    .filename(&cfg.path)
                    .create_if_missing(true)
                    .foreign_keys(true);

                let pool = SqlitePoolOptions::new()
                    .max_connections(5)
                    .connect_with(options)
                    .await?;

                Ok(DbPool::Sqlite(pool))
            }
            DatabaseConfig::Postgres(cfg) => {
                let mut options = PgConnectOptions::new()
                    .host(&cfg.host)
                    .port(cfg.port)
                    .database(&cfg.database)
                    .username(&cfg.user)
                    .ssl_mode(cfg.sslmode.into());
                if let Some(password) = &cfg.password {
                    options = options.password(password);
                }

                let pool = PgPoolOptions::new()
                    .max_connections(5)
                    .connect_with(options)
                    .await?;

                Ok(DbPool::Postgres(pool))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::SqliteConfig;
    use std::path::Path;

    #[test]
    fn with_base_directory_prefixes_dot_prefixed_names_with_another_dot_slash() {
        // `starts_with(".")` compares path *components*, not raw characters:
        // the single component ".laks" is not the `CurDir` component ".", so
        // this still gets a "./" prefix added, producing "./.laks/...".
        // This the exact value `SqliteConfig::default()` (base ".laks")
        // produces in production, not just a test artifact.
        let config = SqliteConfig::with_base_directory(".laks");
        assert_eq!(config.path, Path::new("./.laks/laks.sqlite"));
    }

    #[test]
    fn with_base_directory_leaves_an_explicit_dot_slash_path_untouched() {
        let config = SqliteConfig::with_base_directory("./already-relative");
        assert_eq!(config.path, Path::new("./already-relative/laks.sqlite"));
    }

    #[test]
    fn with_base_directory_prefixes_a_bare_relative_path_with_dot_slash() {
        let config = SqliteConfig::with_base_directory("data");
        assert_eq!(config.path, Path::new("./data/laks.sqlite"));
    }

    #[test]
    fn with_base_directory_leaves_an_absolute_path_untouched() {
        let config = SqliteConfig::with_base_directory("/var/lib/laks");
        assert_eq!(config.path, Path::new("/var/lib/laks/laks.sqlite"));
    }

    #[test]
    fn connection_string_uses_forward_slashes_and_rwc_mode() {
        let config = SqliteConfig::with_base_directory("data");
        assert_eq!(
            config.connection_string(),
            "sqlite://./data/laks.sqlite?mode=rwc"
        );
    }

    mod resolve_env {
        use super::super::{
            DatabaseConfig, DatabaseConfigError, PostgresConfig, PostgresSslMode, SqliteConfig,
        };
        use std::{collections::HashMap, env::VarError, path::PathBuf};

        /// Builds a lookup closure for [`DatabaseConfig::resolve_with_lookup`]
        /// backed by a fixed map, so these tests never touch real process
        /// environment variables (which would be unsound to mutate from
        /// parallel tests).
        fn lookup_from(
            vars: HashMap<&'static str, &'static str>,
        ) -> impl FnMut(&'static str) -> Result<String, VarError> {
            move |name| {
                vars.get(name)
                    .map(|value| (*value).to_owned())
                    .ok_or(VarError::NotPresent)
            }
        }

        #[test]
        fn env_unset_keeps_the_toml_sourced_sqlite_path() {
            let toml = DatabaseConfig::Sqlite(SqliteConfig {
                path: PathBuf::from("from-toml.sqlite"),
            });

            let (resolved, overrides) = toml
                .resolve_with_lookup(lookup_from(HashMap::new()))
                .expect("resolve_with_lookup should succeed with no env vars set");

            assert_eq!(
                resolved,
                DatabaseConfig::Sqlite(SqliteConfig {
                    path: PathBuf::from("from-toml.sqlite"),
                })
            );
            assert!(!overrides.any(), "expected no overrides, got {overrides:?}");
        }

        #[test]
        fn sqlite_path_env_var_takes_precedence_over_the_toml_value() {
            let toml = DatabaseConfig::Sqlite(SqliteConfig {
                path: PathBuf::from("from-toml.sqlite"),
            });
            let lookup = lookup_from(HashMap::from([(
                super::super::SQLITE_PATH_ENV,
                "from-env.sqlite",
            )]));

            let (resolved, overrides) = toml
                .resolve_with_lookup(lookup)
                .expect("resolve_with_lookup should succeed");

            assert_eq!(
                resolved,
                DatabaseConfig::Sqlite(SqliteConfig {
                    path: PathBuf::from("from-env.sqlite"),
                })
            );
            assert!(overrides.path, "expected the path override to be recorded");
            assert!(!overrides.backend);
        }

        #[test]
        fn database_type_env_var_switches_backend_and_uses_that_backends_defaults() {
            let toml = DatabaseConfig::Sqlite(SqliteConfig {
                path: PathBuf::from("from-toml.sqlite"),
            });
            let lookup = lookup_from(HashMap::from([(
                super::super::DATABASE_TYPE_ENV,
                "postgres",
            )]));

            let (resolved, overrides) = toml
                .resolve_with_lookup(lookup)
                .expect("resolve_with_lookup should succeed");

            // Switching backend via env must not carry over any sqlite-only
            // state; the other backend's own defaults apply instead.
            assert_eq!(
                resolved,
                DatabaseConfig::Postgres(PostgresConfig::default())
            );
            assert!(overrides.backend);
        }

        #[test]
        fn postgres_fields_are_overridden_independently() {
            let toml = DatabaseConfig::Postgres(PostgresConfig {
                host: "toml-host".to_owned(),
                port: 1111,
                database: "toml-db".to_owned(),
                user: "toml-user".to_owned(),
                password: Some("toml-password".to_owned()),
                sslmode: PostgresSslMode::Disable,
            });
            let lookup = lookup_from(HashMap::from([
                (super::super::POSTGRES_HOST_ENV, "env-host"),
                (super::super::POSTGRES_PORT_ENV, "2222"),
            ]));

            let (resolved, overrides) = toml
                .resolve_with_lookup(lookup)
                .expect("resolve_with_lookup should succeed");

            assert_eq!(
                resolved,
                DatabaseConfig::Postgres(PostgresConfig {
                    host: "env-host".to_owned(),
                    port: 2222,
                    database: "toml-db".to_owned(),
                    user: "toml-user".to_owned(),
                    password: Some("toml-password".to_owned()),
                    sslmode: PostgresSslMode::Disable,
                })
            );
            assert!(overrides.host);
            assert!(overrides.port);
            assert!(!overrides.database);
            assert!(!overrides.user);
            assert!(!overrides.password);
            assert!(!overrides.sslmode);
        }

        #[test]
        fn an_unparsable_port_env_var_is_a_descriptive_error() {
            let toml = DatabaseConfig::Postgres(PostgresConfig::default());
            let lookup = lookup_from(HashMap::from([(
                super::super::POSTGRES_PORT_ENV,
                "not-a-port",
            )]));

            let error = toml
                .resolve_with_lookup(lookup)
                .expect_err("a non-numeric port must be rejected");
            assert!(matches!(error, DatabaseConfigError::InvalidPort { .. }));
        }

        #[test]
        fn an_empty_sqlite_path_env_var_is_rejected_instead_of_silently_ignored() {
            let toml = DatabaseConfig::Sqlite(SqliteConfig::default());
            let lookup = lookup_from(HashMap::from([(super::super::SQLITE_PATH_ENV, "")]));

            let error = toml
                .resolve_with_lookup(lookup)
                .expect_err("an empty env var must be rejected, not treated as unset");
            assert!(matches!(error, DatabaseConfigError::Empty { .. }));
        }
    }
}
