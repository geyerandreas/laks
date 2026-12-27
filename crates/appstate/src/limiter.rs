use laks_common::email_address::EmailAddress;
use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Default)]
pub struct VerificationRateLimiter {
    inner: std::sync::Arc<Mutex<HashMap<String, (Instant, u32)>>>,
}

impl VerificationRateLimiter {
    #[must_use]
    pub fn allow(&self, email: &EmailAddress) -> bool {
        let key = email.with_lowercase_domain();
        let now = Instant::now();

        let Ok(mut entries) = self.inner.lock() else {
            return false;
        };

        if let Some(entry) = entries.get_mut(key.as_ref()) {
            if now.duration_since(entry.0) >= Duration::from_secs(15 * 60) {
                *entry = (now, 1);
                true
            } else if entry.1 < 3 {
                entry.1 = entry.1.saturating_add(1);
                true
            } else {
                false
            }
        } else {
            entries.insert(key.into_owned(), (now, 1));
            true
        }
    }
}
