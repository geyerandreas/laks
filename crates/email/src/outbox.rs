use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{EmailError, EmailMessage};

#[derive(Clone)]
pub struct PayloadCipher {
    cipher: Aes256Gcm,
}

impl PayloadCipher {
    #[must_use]
    pub fn generate() -> Self {
        let mut key = [0_u8; 32];
        let _ = getrandom::fill(&mut key);
        Self {
            cipher: Aes256Gcm::new(&Key::<Aes256Gcm>::from(key)),
        }
    }

    pub fn from_base64_key(value: &str) -> Result<Self, EmailError> {
        let bytes = STANDARD.decode(value).map_err(|_| EmailError::Permanent)?;
        let key: [u8; 32] = bytes.try_into().map_err(|_| EmailError::Permanent)?;
        Ok(Self {
            cipher: Aes256Gcm::new(&Key::<Aes256Gcm>::from(key)),
        })
    }

    pub fn from_env() -> Option<Self> {
        std::env::var("LAKS_EMAIL_OUTBOX_KEY")
            .ok()
            .and_then(|value| Self::from_base64_key(&value).ok())
    }

    pub fn encrypt(&self, message: &EmailMessage) -> Result<String, EmailError> {
        let plaintext = serde_json::to_vec(message).map_err(|_| EmailError::Serialization)?;
        let mut nonce_bytes = [0_u8; 12];
        getrandom::fill(&mut nonce_bytes).map_err(|_| EmailError::Serialization)?;
        let nonce =
            Nonce::try_from(nonce_bytes.as_slice()).map_err(|_| EmailError::Serialization)?;
        let ciphertext = self
            .cipher
            .encrypt(&nonce, plaintext.as_ref())
            .map_err(|_| EmailError::Serialization)?;
        let mut envelope = nonce_bytes.to_vec();
        envelope.extend(ciphertext);
        Ok(STANDARD.encode(envelope))
    }

    pub fn decrypt(&self, envelope: &str) -> Result<EmailMessage, EmailError> {
        let envelope = STANDARD
            .decode(envelope)
            .map_err(|_| EmailError::Serialization)?;
        if envelope.len() < 12 {
            return Err(EmailError::Serialization);
        }
        let (nonce_bytes, ciphertext) = envelope.split_at(12);
        let nonce = Nonce::try_from(nonce_bytes).map_err(|_| EmailError::Serialization)?;
        let plaintext = self
            .cipher
            .decrypt(&nonce, ciphertext)
            .map_err(|_| EmailError::Serialization)?;
        serde_json::from_slice(&plaintext).map_err(|_| EmailError::Serialization)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxStatus {
    Pending,
    Processing,
    Sent,
    Failed,
    DeadLetter,
}

#[derive(Debug, Clone)]
pub struct EmailOutboxEntry {
    pub id: Uuid,
    pub payload: String,
    pub status: String,
    pub attempt_count: i64,
    pub next_attempt_at: DateTime<Utc>,
    pub processed_at: Option<DateTime<Utc>>,
    pub last_error: Option<String>,
    pub locked_until: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

impl EmailOutboxEntry {
    #[must_use]
    pub fn status(&self) -> Option<OutboxStatus> {
        match self.status.as_str() {
            "pending" => Some(OutboxStatus::Pending),
            "processing" => Some(OutboxStatus::Processing),
            "sent" => Some(OutboxStatus::Sent),
            "failed" => Some(OutboxStatus::Failed),
            "dead_letter" => Some(OutboxStatus::DeadLetter),
            _ => None,
        }
    }
}

/// Persistence for the email outbox.
#[async_trait::async_trait]
pub trait EmailOutboxStore: Send + Sync {
    /// Stores a pending entry unless the idempotency key already exists.
    async fn enqueue_email(&self, payload: &str, idempotency_key: &str)
    -> Result<Uuid, EmailError>;

    /// Leases the oldest entry that is due, including entries with an expired lease.
    async fn claim_email(&self, lease: Duration) -> Result<Option<EmailOutboxEntry>, EmailError>;

    /// Marks an entry sent and erases its payload.
    async fn mark_email_sent(&self, id: Uuid) -> Result<(), EmailError>;

    async fn mark_email_retry(
        &self,
        id: Uuid,
        next_attempt_at: DateTime<Utc>,
        error: &str,
        dead_letter: bool,
    ) -> Result<(), EmailError>;
}

pub async fn enqueue<S: EmailOutboxStore + ?Sized>(
    store: &S,
    message: &EmailMessage,
    cipher: &PayloadCipher,
    idempotency_key: &str,
) -> Result<Uuid, EmailError> {
    let payload = cipher.encrypt(message)?;
    store.enqueue_email(&payload, idempotency_key).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cipher_round_trips_typed_message() {
        let cipher = PayloadCipher::generate();
        let message = EmailMessage {
            to: laks_common::email_address::EmailAddress::new_unchecked("person@example.com"),
            locale: crate::Locale::default(),
            template: crate::EmailTemplate::PasswordReset {
                reset_url: "https://example.com/reset?token=secret".to_owned(),
            },
        };
        let encrypted = cipher.encrypt(&message).expect("message should encrypt");
        assert!(!encrypted.contains("secret"));
        assert_eq!(
            cipher.decrypt(&encrypted).expect("message should decrypt"),
            message
        );
    }
}
