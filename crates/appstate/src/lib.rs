use axum::extract::FromRef;

use laks_email::outbox::PayloadCipher;
use laks_settings::database::DbPool;
use laks_settings::mail::EmailVerificationSettings;
use laks_settings::oauth2::OAuth2;
use laks_storage::file::FileStorage;

mod limiter;

pub use limiter::VerificationRateLimiter;

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub storage: FileStorage,
    pub oauth2: OAuth2,
    pub email_verification: EmailVerificationSettings,
    pub resend_limiter: VerificationRateLimiter,
    pub email_outbox_cipher: Option<PayloadCipher>,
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
