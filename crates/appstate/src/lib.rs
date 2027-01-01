use axum::extract::FromRef;

use laks_db::DatabaseProvider;
use laks_email::outbox::PayloadCipher;
use laks_settings::database::{DatabaseConfig, DatabaseEnvOverrides};
use laks_settings::mail::EmailVerificationSettings;
use laks_settings::oauth2::OAuth2;
use laks_storage::file::FileStorage;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::RwLock;

mod limiter;

pub use limiter::VerificationRateLimiter;

pub struct AppState {
    pub database: Arc<dyn DatabaseProvider>,
    pub storage: FileStorage,
    pub oauth2: OAuth2,
    pub proxy: bool,
    pub email_verification: EmailVerificationSettings,
    pub resend_limiter: VerificationRateLimiter,
    pub email_outbox_cipher: Option<PayloadCipher>,
    pub database_settings: Arc<DatabaseSettingsState>,
}

/// Shared state backing the database settings API (`routes::settings` in the
/// `laks` crate): what is currently live, what environment variables pin in
/// place regardless of any config file edit, and what has been persisted to
/// disk but not yet applied (since the connection pool is only ever created
/// once, at process startup).
pub struct DatabaseSettingsState {
    /// Path of the TOML config file settings changes are read from/persisted to.
    pub config_path: PathBuf,
    /// The database config actually used to open `AppState::database` — the
    /// `ENV > TOML > defaults`-resolved value the server connected with at
    /// startup. Environment variables do not change for the life of the
    /// process, so this never changes without a restart.
    pub active: DatabaseConfig,
    /// Which fields of `active` came from a process environment variable
    /// rather than the config file/built-in defaults. Computed once at
    /// startup (alongside `active`), for the same reason.
    pub env_overrides: DatabaseEnvOverrides,
    /// The most recently persisted (TOML-file) database config, and whether
    /// it still matches `active` (re-resolved against the current
    /// environment) — i.e. whether a restart is needed for it to take effect.
    pub persisted: RwLock<PersistedDatabaseConfig>,
}

pub struct PersistedDatabaseConfig {
    pub config: DatabaseConfig,
    pub restart_required: bool,
}

#[cfg(test)]
mod tests {
    use laks_common::email_address::EmailAddress;

    use super::VerificationRateLimiter;

    #[test]
    fn resend_limiter_allows_three_requests_per_window() {
        let limiter = VerificationRateLimiter::default();
        assert!(limiter.allow(&EmailAddress::new_unchecked("person@example.com")));
        assert!(limiter.allow(&EmailAddress::new_unchecked("person@example.com")));
        assert!(limiter.allow(&EmailAddress::new_unchecked("person@example.com")));
        assert!(!limiter.allow(&EmailAddress::new_unchecked("person@example.com")));
        assert!(limiter.allow(&EmailAddress::new_unchecked("other@example.com")));
    }
}

impl FromRef<AppState> for Arc<dyn DatabaseProvider> {
    fn from_ref(input: &AppState) -> Self {
        input.database.clone()
    }
}

impl FromRef<AppState> for FileStorage {
    fn from_ref(input: &AppState) -> Self {
        input.storage.clone()
    }
}
