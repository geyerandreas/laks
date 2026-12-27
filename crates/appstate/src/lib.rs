use axum::extract::FromRef;
use laks_settings::database::DbPool;
use laks_settings::oauth2::OAuth2;
use laks_settings::settings::EmailVerificationSettings;
use laks_storage::file::FileStorage;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

mod mailer;

pub use mailer::Mailer;

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub storage: FileStorage,
    pub oauth2: OAuth2,
    pub mailer: Option<Mailer>,
    pub email_verification: EmailVerificationSettings,
    pub resend_limiter: VerificationRateLimiter,
}

#[derive(Clone, Default)]
pub struct VerificationRateLimiter {
    inner: std::sync::Arc<Mutex<HashMap<String, (Instant, u32)>>>,
}

impl VerificationRateLimiter {
    #[must_use]
    pub fn allow(&self, email: &str) -> bool {
        let now = Instant::now();
        let Ok(mut entries) = self.inner.lock() else {
            return false;
        };
        let entry = entries
            .entry(email.to_ascii_lowercase())
            .or_insert((now, 0));
        if now.duration_since(entry.0) >= Duration::from_secs(15 * 60) {
            *entry = (now, 1);
            true
        } else if entry.1 < 3 {
            entry.1 = entry.1.saturating_add(1);
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::VerificationRateLimiter;

    #[test]
    fn resend_limiter_allows_three_requests_per_window() {
        let limiter = VerificationRateLimiter::default();
        assert!(limiter.allow("person@example.com"));
        assert!(limiter.allow("person@example.com"));
        assert!(limiter.allow("person@example.com"));
        assert!(!limiter.allow("person@example.com"));
        assert!(limiter.allow("other@example.com"));
    }
}

impl FromRef<AppState> for DbPool {
    fn from_ref(input: &AppState) -> Self {
        input.pool.clone()
    }
}

impl FromRef<AppState> for FileStorage {
    fn from_ref(input: &AppState) -> Self {
        input.storage.clone()
    }
}
