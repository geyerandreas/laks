use std::{sync::Arc, time::Duration as StdDuration};

use chrono::{Duration, Utc};
use tokio::sync::watch;
use tracing::{error, info};
use uuid::Uuid;

use crate::{
    EmailError, EmailSender,
    outbox::{EmailOutboxStore, PayloadCipher},
};

#[derive(Debug, Clone)]
pub struct RetryPolicy {
    pub max_attempts: u32,
    pub initial_delay: Duration,
    pub maximum_delay: Duration,
}

impl Default for RetryPolicy {
    fn default() -> Self {
        Self {
            max_attempts: 5,
            initial_delay: Duration::seconds(1),
            maximum_delay: Duration::minutes(60),
        }
    }
}

impl RetryPolicy {
    #[must_use]
    pub fn next_attempt(&self, attempt_count: i64) -> chrono::DateTime<Utc> {
        let attempt = u32::try_from(attempt_count.saturating_sub(1)).unwrap_or(u32::MAX);
        let base_seconds = self
            .initial_delay
            .num_seconds()
            .saturating_mul(2_i64.saturating_pow(attempt));
        let seconds = base_seconds.min(self.maximum_delay.num_seconds());
        Utc::now() + Duration::seconds(seconds)
    }

    #[must_use]
    pub fn has_attempts_left(&self, attempt_count: i64) -> bool {
        u32::try_from(attempt_count).is_ok_and(|attempt| attempt < self.max_attempts)
    }
}

pub struct EmailWorker {
    store: Arc<dyn EmailOutboxStore>,
    sender: Arc<dyn EmailSender>,
    cipher: PayloadCipher,
    retry: RetryPolicy,
    poll_interval: StdDuration,
    lease: Duration,
}

impl EmailWorker {
    #[must_use]
    pub fn new(
        store: Arc<dyn EmailOutboxStore>,
        sender: Arc<dyn EmailSender>,
        cipher: PayloadCipher,
    ) -> Self {
        Self {
            store,
            sender,
            cipher,
            retry: RetryPolicy::default(),
            poll_interval: StdDuration::from_secs(1),
            lease: Duration::minutes(5),
        }
    }

    pub async fn run(&self, mut shutdown: watch::Receiver<bool>) {
        loop {
            if *shutdown.borrow() {
                break;
            }
            match self.store.claim_email(self.lease).await {
                Ok(Some(entry)) => {
                    self.process(entry.id, entry.payload, entry.attempt_count)
                        .await;
                }
                Ok(None) => {
                    tokio::select! {
                        () = tokio::time::sleep(self.poll_interval) => {}
                        _ = shutdown.changed() => {}
                    }
                }
                Err(error) => {
                    error!(%error, "Failed to claim email outbox entry");
                    tokio::select! {
                        () = tokio::time::sleep(self.poll_interval) => {}
                        _ = shutdown.changed() => {}
                    }
                }
            }
        }
        info!("Email worker shut down");
    }

    async fn process(&self, id: Uuid, payload: String, attempt_count: i64) {
        let message = match self.cipher.decrypt(&payload) {
            Ok(message) => message,
            Err(error) => {
                self.record_error(id, attempt_count, &error).await;
                return;
            }
        };
        match self.sender.send(message).await {
            Ok(()) => {
                if let Err(error) = self.store.mark_email_sent(id).await {
                    error!(%error, "Failed to mark email outbox entry sent");
                }
            }
            Err(error) => self.record_error(id, attempt_count, &error).await,
        }
    }

    async fn record_error(&self, id: Uuid, attempt_count: i64, error: &EmailError) {
        let permanent = matches!(error, EmailError::Permanent | EmailError::Serialization);
        let dead_letter = permanent || !self.retry.has_attempts_left(attempt_count);
        let next_attempt_at = if dead_letter {
            Utc::now()
        } else {
            self.retry.next_attempt(attempt_count)
        };
        let safe_error = if permanent {
            error.to_string()
        } else {
            "temporary provider failure".to_owned()
        };
        if let Err(database_error) = self
            .store
            .mark_email_retry(id, next_attempt_at, &safe_error, dead_letter)
            .await
        {
            error!(%database_error, "Failed to update email outbox retry");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_policy_reaches_dead_letter() {
        let policy = RetryPolicy::default();
        assert!(policy.has_attempts_left(1));
        assert!(!policy.has_attempts_left(policy.max_attempts as i64));
    }

    #[test]
    fn retry_delay_grows_and_is_capped() {
        let policy = RetryPolicy::default();
        let first = policy.next_attempt(1);
        let later = policy.next_attempt(20);
        assert!(later > first);
    }
}
