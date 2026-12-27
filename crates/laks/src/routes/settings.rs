use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Json;
use axum::extract::State;
use axum::http::StatusCode;
use laks_appstate::AppState;
use laks_settings::database::{
    DatabaseConfig, DatabaseEnvOverrides, PostgresConfig, PostgresSslMode, SqliteConfig,
};
use laks_settings::settings::Settings;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::auth::AuthUser;
use crate::routes::error::ProblemDetails;

/// How long a connection attempt made by `test-connection` may take before
/// it is treated as a failure rather than left to hang indefinitely.
const TEST_CONNECTION_TIMEOUT: Duration = Duration::from_secs(5);

/// Creates the settings management routes.
pub fn create_routes() -> OpenApiRouter<Arc<AppState>> {
    OpenApiRouter::new()
        .routes(routes!(get_database_settings, update_database_settings))
        .routes(routes!(test_database_connection))
}

/// API-facing mirror of [`laks_settings::database::PostgresSslMode`].
///
/// `laks-settings` deliberately has no `utoipa` dependency, so the settings
/// routes keep their own request/response DTOs (mirroring the convention in
/// `routes/user.rs`, where `UserPublic` is distinct from `laks_db::users::User`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "kebab-case")]
enum DatabaseSslModeDto {
    Disable,
    Allow,
    Prefer,
    Require,
    VerifyCa,
    VerifyFull,
}

impl From<PostgresSslMode> for DatabaseSslModeDto {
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

impl From<DatabaseSslModeDto> for PostgresSslMode {
    fn from(value: DatabaseSslModeDto) -> Self {
        match value {
            DatabaseSslModeDto::Disable => Self::Disable,
            DatabaseSslModeDto::Allow => Self::Allow,
            DatabaseSslModeDto::Prefer => Self::Prefer,
            DatabaseSslModeDto::Require => Self::Require,
            DatabaseSslModeDto::VerifyCa => Self::VerifyCa,
            DatabaseSslModeDto::VerifyFull => Self::VerifyFull,
        }
    }
}

/// A database configuration as returned to API clients. Never echoes a
/// configured postgres password back (`password_set` reports whether one is
/// stored, matching the `UserPublic`/`MailSettings` secret-masking convention).
#[derive(Debug, Serialize, ToSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
enum DatabaseConfigDto {
    Sqlite {
        path: String,
    },
    Postgres {
        host: String,
        port: u16,
        database: String,
        user: String,
        password_set: bool,
        sslmode: DatabaseSslModeDto,
    },
}

impl From<&DatabaseConfig> for DatabaseConfigDto {
    fn from(value: &DatabaseConfig) -> Self {
        match value {
            DatabaseConfig::Sqlite(cfg) => Self::Sqlite {
                path: cfg.path.to_string_lossy().into_owned(),
            },
            DatabaseConfig::Postgres(cfg) => Self::Postgres {
                host: cfg.host.clone(),
                port: cfg.port,
                database: cfg.database.clone(),
                user: cfg.user.clone(),
                password_set: cfg.password.is_some(),
                sslmode: cfg.sslmode.into(),
            },
        }
    }
}

/// A requested database configuration change.
///
/// For the postgres variant, `password` follows "keep unless provided"
/// semantics: omitted or `null` keeps whatever password is already stored,
/// an empty string explicitly clears it, and any other value replaces it.
#[derive(Deserialize, ToSchema)]
#[serde(tag = "type", rename_all = "lowercase")]
enum DatabaseSettingsRequest {
    Sqlite {
        path: String,
    },
    Postgres {
        host: String,
        port: u16,
        database: String,
        user: String,
        #[serde(default)]
        password: Option<String>,
        sslmode: DatabaseSslModeDto,
    },
}

impl DatabaseSettingsRequest {
    /// Merges this request into `existing`, applying the postgres
    /// "keep unless provided" password semantics described on the type.
    fn merge(self, existing: &DatabaseConfig) -> DatabaseConfig {
        match self {
            Self::Sqlite { path } => DatabaseConfig::Sqlite(SqliteConfig {
                path: PathBuf::from(path),
            }),
            Self::Postgres {
                host,
                port,
                database,
                user,
                password,
                sslmode,
            } => {
                let existing_password = match existing {
                    DatabaseConfig::Postgres(cfg) => cfg.password.clone(),
                    DatabaseConfig::Sqlite(_) => None,
                };
                let password = match password {
                    None => existing_password,
                    Some(value) if value.is_empty() => None,
                    Some(value) => Some(value),
                };
                DatabaseConfig::Postgres(PostgresConfig {
                    host,
                    port,
                    database,
                    user,
                    password,
                    sslmode: sslmode.into(),
                })
            }
        }
    }
}

fn restore_environment_pinned_values(
    persisted: &DatabaseConfig,
    requested: DatabaseConfig,
    overrides: DatabaseEnvOverrides,
) -> DatabaseConfig {
    match (persisted, requested) {
        (DatabaseConfig::Sqlite(persisted), DatabaseConfig::Sqlite(mut requested)) => {
            if overrides.path {
                requested.path = persisted.path.clone();
            }
            DatabaseConfig::Sqlite(requested)
        }
        (DatabaseConfig::Postgres(persisted), DatabaseConfig::Postgres(mut requested)) => {
            if overrides.host {
                requested.host = persisted.host.clone();
            }
            if overrides.port {
                requested.port = persisted.port;
            }
            if overrides.database {
                requested.database = persisted.database.clone();
            }
            if overrides.user {
                requested.user = persisted.user.clone();
            }
            if overrides.password {
                requested.password = persisted.password.clone();
            }
            if overrides.sslmode {
                requested.sslmode = persisted.sslmode;
            }
            DatabaseConfig::Postgres(requested)
        }
        (_, requested) => requested,
    }
}

#[derive(Debug, Serialize, ToSchema)]
struct DatabaseEnvOverridesDto {
    backend: bool,
    path: bool,
    host: bool,
    port: bool,
    database: bool,
    user: bool,
    password: bool,
    sslmode: bool,
}

impl From<DatabaseEnvOverrides> for DatabaseEnvOverridesDto {
    fn from(value: DatabaseEnvOverrides) -> Self {
        Self {
            backend: value.backend,
            path: value.path,
            host: value.host,
            port: value.port,
            database: value.database,
            user: value.user,
            password: value.password,
            sslmode: value.sslmode,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
struct DatabaseSettingsResponse {
    database: DatabaseConfigDto,
    /// Which fields of `database` are pinned by a process environment
    /// variable and therefore cannot be changed by this API alone.
    env_overrides: DatabaseEnvOverridesDto,
    /// Whether the persisted config has diverged from what the running
    /// process actually connected with, i.e. a restart is required for a
    /// previous change to this settings page to take effect.
    restart_required: bool,
}

impl DatabaseSettingsResponse {
    fn new(
        config: &DatabaseConfig,
        env_overrides: DatabaseEnvOverrides,
        restart_required: bool,
    ) -> Self {
        Self {
            database: DatabaseConfigDto::from(config),
            env_overrides: DatabaseEnvOverridesDto::from(env_overrides),
            restart_required,
        }
    }
}

#[derive(Debug, Serialize, ToSchema)]
struct TestConnectionResponse {
    success: bool,
    message: String,
}

/// Get the current database settings
#[utoipa::path(
    get,
    path = "/database",
    tag = "settings",
    responses(
        (status = 200, description = "Current database settings", body = DatabaseSettingsResponse),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Administrator access required"),
    ),
)]
async fn get_database_settings(
    AuthUser { user, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<DatabaseSettingsResponse>, StatusCode> {
    if !user.is_admin {
        return Err(StatusCode::FORBIDDEN);
    }

    let persisted = state.database_settings.persisted.read().await;
    Ok(Json(DatabaseSettingsResponse::new(
        &persisted.config,
        state.database_settings.env_overrides,
        persisted.restart_required,
    )))
}

/// Update the database settings
///
/// Validates and persists the new configuration to the config file, but
/// does not apply it to the running process: the live connection pool is
/// only ever created once, at startup, so a restart is required.
#[utoipa::path(
    put,
    path = "/database",
    tag = "settings",
    request_body = DatabaseSettingsRequest,
    responses(
        (status = 200, description = "Database settings updated", body = DatabaseSettingsResponse),
        (status = 400, description = "Invalid database configuration"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Administrator access required"),
    ),
)]
async fn update_database_settings(
    AuthUser { user, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<DatabaseSettingsRequest>,
) -> Result<Json<DatabaseSettingsResponse>, ProblemDetails> {
    if !user.is_admin {
        return Err(ProblemDetails::new(
            StatusCode::FORBIDDEN,
            "Administrator access required",
            "Only administrators may change the database settings.",
        ));
    }

    let mut persisted = state.database_settings.persisted.write().await;
    let requested = payload.merge(&persisted.config);
    let (_, overrides) = requested.resolve_env().map_err(|error| {
        ProblemDetails::new(
            StatusCode::BAD_REQUEST,
            "Invalid database environment configuration",
            error.to_string(),
        )
    })?;
    let new_config = restore_environment_pinned_values(&persisted.config, requested, overrides);
    new_config.validate().map_err(|error| {
        ProblemDetails::new(
            StatusCode::BAD_REQUEST,
            "Invalid database configuration",
            error.to_string(),
        )
    })?;

    persist_database_config(&state.database_settings.config_path, &new_config).map_err(
        |error| {
            tracing::error!(%error, "Failed to persist database settings");
            ProblemDetails::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to persist database settings",
                "The configuration file could not be written.",
            )
        },
    )?;

    let restart_required = match new_config.resolve_env() {
        Ok((resolved, _)) => resolved != state.database_settings.active,
        // An env-only error (e.g. an unparsable env var) does not block
        // persisting the TOML-level config; it just means we cannot yet
        // confirm it matches what's live, so a restart is assumed required.
        Err(_) => true,
    };

    persisted.config = new_config;
    persisted.restart_required = restart_required;

    Ok(Json(DatabaseSettingsResponse::new(
        &persisted.config,
        state.database_settings.env_overrides,
        persisted.restart_required,
    )))
}

/// Reads the settings file at `config_path` (falling back to defaults if it
/// does not exist yet, same as server startup), replaces its `database`
/// section, and writes it back so the other sections are preserved.
fn persist_database_config(
    config_path: &std::path::Path,
    new_config: &DatabaseConfig,
) -> Result<(), Box<dyn std::error::Error>> {
    let toml_text = match std::fs::read_to_string(config_path) {
        Ok(raw) => {
            let mut document: toml::Table = toml::from_str(&raw)?;
            document.insert("database".to_owned(), database_toml_value(new_config)?);
            toml::to_string_pretty(&document)?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            let mut settings = Settings::default();
            settings.database = new_config.clone();
            let mut document: toml::Table = toml::from_str(&toml::to_string_pretty(&settings)?)?;
            document.insert("database".to_owned(), database_toml_value(new_config)?);
            toml::to_string_pretty(&document)?
        }
        Err(error) => return Err(error.into()),
    };
    std::fs::write(config_path, toml_text)?;
    Ok(())
}

fn database_toml_value(config: &DatabaseConfig) -> Result<toml::Value, toml::ser::Error> {
    let mut value = toml::Value::try_from(config)?;
    if let (toml::Value::Table(table), DatabaseConfig::Postgres(postgres)) = (&mut value, config) {
        match postgres.password.as_deref() {
            Some(password) => {
                table.insert(
                    "password".to_owned(),
                    toml::Value::String(password.to_owned()),
                );
            }
            None => {
                table.remove("password");
            }
        }
    }
    Ok(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn postgres_password_is_persisted_but_clearing_removes_it() {
        let mut config = DatabaseConfig::Postgres(PostgresConfig {
            password: Some("secret".to_owned()),
            ..PostgresConfig::default()
        });
        let value = database_toml_value(&config).expect("serialize database config");
        let table = value.as_table().expect("database config table");
        assert_eq!(
            table.get("password").and_then(toml::Value::as_str),
            Some("secret")
        );

        if let DatabaseConfig::Postgres(postgres) = &mut config {
            postgres.password = None;
        }
        let value = database_toml_value(&config).expect("serialize cleared database config");
        let table = value.as_table().expect("database config table");
        assert!(table.get("password").is_none());
    }
}

/// Test connectivity for a (not necessarily yet persisted) database
/// configuration
///
/// Attempts to open a connection pool with the given settings and run a
/// trivial query, without persisting anything or affecting the live
/// connection pool.
#[utoipa::path(
    post,
    path = "/database/test-connection",
    tag = "settings",
    request_body = DatabaseSettingsRequest,
    responses(
        (status = 200, description = "Connection attempt result", body = TestConnectionResponse),
        (status = 400, description = "Invalid database configuration"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Administrator access required"),
    ),
)]
async fn test_database_connection(
    AuthUser { user, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<DatabaseSettingsRequest>,
) -> Result<Json<TestConnectionResponse>, ProblemDetails> {
    if !user.is_admin {
        return Err(ProblemDetails::new(
            StatusCode::FORBIDDEN,
            "Administrator access required",
            "Only administrators may test the database settings.",
        ));
    }

    let candidate = {
        let persisted = state.database_settings.persisted.read().await;
        payload.merge(&persisted.config)
    };
    let (candidate, _) = candidate.resolve_env().map_err(|error| {
        ProblemDetails::new(
            StatusCode::BAD_REQUEST,
            "Invalid database environment configuration",
            error.to_string(),
        )
    })?;
    candidate.validate().map_err(|error| {
        ProblemDetails::new(
            StatusCode::BAD_REQUEST,
            "Invalid database configuration",
            error.to_string(),
        )
    })?;

    let response = match tokio::time::timeout(TEST_CONNECTION_TIMEOUT, candidate.connect()).await {
        Ok(Ok(pool)) => {
            let probe = match &pool {
                laks_settings::database::DbPool::Sqlite(raw) => {
                    sqlx::query("SELECT 1").execute(raw).await.err()
                }
                laks_settings::database::DbPool::Postgres(raw) => {
                    sqlx::query("SELECT 1").execute(raw).await.err()
                }
            };
            match &pool {
                laks_settings::database::DbPool::Sqlite(raw) => raw.close().await,
                laks_settings::database::DbPool::Postgres(raw) => raw.close().await,
            }
            match probe {
                None => TestConnectionResponse {
                    success: true,
                    message: "Connected successfully.".to_owned(),
                },
                Some(error) => TestConnectionResponse {
                    success: false,
                    message: format!("Connected, but the test query failed: {error}"),
                },
            }
        }
        Ok(Err(error)) => TestConnectionResponse {
            success: false,
            message: format!("Could not connect: {error}"),
        },
        Err(_) => TestConnectionResponse {
            success: false,
            message: "Could not connect: the attempt timed out.".to_owned(),
        },
    };

    Ok(Json(response))
}
