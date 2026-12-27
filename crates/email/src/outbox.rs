use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, KeyInit},
};
use base64::{Engine as _, engine::general_purpose::STANDARD};
use chrono::{DateTime, Duration, Utc};
use laks_settings::database::DbPool;
use serde::{Deserialize, Serialize};
use sqlx::FromRow;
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

#[derive(Debug, Clone, FromRow)]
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

pub async fn enqueue(
    pool: &DbPool,
    message: &EmailMessage,
    cipher: &PayloadCipher,
    idempotency_key: &str,
) -> Result<Uuid, EmailError> {
    let payload = cipher.encrypt(message)?;
    let id = Uuid::now_v7();
    let now = Utc::now();
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query(
                "INSERT INTO email_outbox
                 (id, payload, idempotency_key, status, attempt_count,
                  next_attempt_at, processed_at, last_error, locked_until, created_at)
                 VALUES ($1, $2, $3, 'pending', 0, $4, NULL, NULL, NULL, $5)
                 ON CONFLICT(idempotency_key) DO NOTHING",
            )
            .bind(id)
            .bind(payload)
            .bind(idempotency_key)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(id)
        }
        DbPool::Postgres(pool) => {
            sqlx::query(
                "INSERT INTO email_outbox
                 (id, payload, idempotency_key, status, attempt_count,
                  next_attempt_at, processed_at, last_error, locked_until, created_at)
                 VALUES ($1, $2, $3, 'pending', 0, $4, NULL, NULL, NULL, $5)
                 ON CONFLICT(idempotency_key) DO NOTHING",
            )
            .bind(id)
            .bind(payload)
            .bind(idempotency_key)
            .bind(now)
            .bind(now)
            .execute(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(id)
        }
    }
}

pub async fn claim(pool: &DbPool, lease: Duration) -> Result<Option<EmailOutboxEntry>, EmailError> {
    match pool {
        DbPool::Sqlite(pool) => {
            let now = Utc::now();
            let lease_until = now + lease;
            let entry = sqlx::query_as::<_, EmailOutboxEntry>(
                "UPDATE email_outbox
                 SET status = 'processing',
                     attempt_count = attempt_count + 1,
                     locked_until = $1
                 WHERE id = (
                     SELECT id
                     FROM email_outbox
                     WHERE (status = 'pending' AND next_attempt_at <= $2)
                        OR (status = 'processing' AND locked_until <= $2)
                     ORDER BY created_at
                     LIMIT 1
                 )
                 RETURNING id, payload, status, attempt_count, next_attempt_at,
                           processed_at, last_error, locked_until, created_at",
            )
            .bind(lease_until)
            .bind(now)
            .fetch_optional(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(entry)
        }
        DbPool::Postgres(pool) => {
            let now = Utc::now();
            let lease_until = now + lease;
            let entry = sqlx::query_as::<_, EmailOutboxEntry>(
                "UPDATE email_outbox
                 SET status = 'processing',
                     attempt_count = attempt_count + 1,
                     locked_until = $1
                 WHERE id = (
                     SELECT id
                     FROM email_outbox
                     WHERE (status = 'pending' AND next_attempt_at <= $2)
                        OR (status = 'processing' AND locked_until <= $2)
                     ORDER BY created_at
                     LIMIT 1
                 )
                 RETURNING id, payload, status, attempt_count, next_attempt_at,
                           processed_at, last_error, locked_until, created_at",
            )
            .bind(lease_until)
            .bind(now)
            .fetch_optional(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(entry)
        }
    }
}

pub async fn mark_sent(pool: &DbPool, id: Uuid) -> Result<(), EmailError> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query(
                "UPDATE email_outbox
                 SET status = 'sent', processed_at = $1, payload = '',
                     last_error = NULL, locked_until = NULL
                 WHERE id = $2",
            )
            .bind(Utc::now())
            .bind(id)
            .execute(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(())
        }
        DbPool::Postgres(pool) => {
            sqlx::query(
                "UPDATE email_outbox
                 SET status = 'sent', processed_at = $1, payload = '',
                     last_error = NULL, locked_until = NULL
                 WHERE id = $2",
            )
            .bind(Utc::now())
            .bind(id)
            .execute(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(())
        }
    }
}

pub async fn mark_retry(
    pool: &DbPool,
    id: Uuid,
    next_attempt_at: DateTime<Utc>,
    error: &str,
    dead_letter: bool,
) -> Result<(), EmailError> {
    match pool {
        DbPool::Sqlite(pool) => {
            let status = if dead_letter {
                "dead_letter"
            } else {
                "pending"
            };
            sqlx::query(
                "UPDATE email_outbox
                 SET status = $1, next_attempt_at = $2,
                     last_error = $3, locked_until = NULL,
                     processed_at = CASE WHEN $4 THEN $5 ELSE NULL END
                 WHERE id = $6",
            )
            .bind(status)
            .bind(next_attempt_at)
            .bind(error)
            .bind(dead_letter)
            .bind(Utc::now())
            .bind(id)
            .execute(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(())
        }
        DbPool::Postgres(pool) => {
            let status = if dead_letter {
                "dead_letter"
            } else {
                "pending"
            };
            sqlx::query(
                "UPDATE email_outbox
                 SET status = $1, next_attempt_at = $2,
                     last_error = $3, locked_until = NULL,
                     processed_at = CASE WHEN $4 THEN $5 ELSE NULL END
                 WHERE id = $6",
            )
            .bind(status)
            .bind(next_attempt_at)
            .bind(error)
            .bind(dead_letter)
            .bind(Utc::now())
            .bind(id)
            .execute(pool)
            .await
            .map_err(|_| EmailError::Database)?;
            Ok(())
        }
    }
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
