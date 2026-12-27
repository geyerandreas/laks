use chrono::{DateTime, Utc};
use laks_common::email_address::EmailAddress;
use laks_email::{EmailMessage, EmailTemplate, Locale, outbox::PayloadCipher};
use laks_settings::database::DbPool;
use sha2::{Digest, Sha256};
use sqlx::{Error, FromRow};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow)]
pub struct EmailVerificationToken {
    pub id: Uuid,
    pub user_id: Uuid,
    pub email: EmailAddress,
    pub token_hash: String,
    pub expires_at: DateTime<Utc>,
    pub used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

#[must_use]
pub fn hash_token(raw_token: &str) -> String {
    hex::encode(Sha256::digest(raw_token.as_bytes()))
}

pub fn generate_token() -> Result<String, getrandom::Error> {
    let mut bytes = [0_u8; 32];
    getrandom::fill(&mut bytes)?;
    Ok(hex::encode(bytes))
}

pub async fn issue(
    pool: &DbPool,
    user_id: Uuid,
    email: &EmailAddress,
    expires_at: DateTime<Utc>,
) -> Result<(String, EmailVerificationToken), Error> {
    let raw_token = generate_token().map_err(|error| {
        Error::Protocol(format!(
            "failed to generate secure verification token: {error}"
        ))
    })?;
    let token_hash = hash_token(&raw_token);
    let id = Uuid::now_v7();
    let now = Utc::now();

    match pool {
        DbPool::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;
            sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE user_id = $2 AND used_at IS NULL",
            )
            .bind(now)
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;

            let token = sqlx::query_as::<_, EmailVerificationToken>(
                "INSERT INTO email_verification_tokens
                 (id, user_id, email, token_hash, expires_at, used_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, NULL, $6)
                 RETURNING id, user_id, email, token_hash, expires_at, used_at, created_at",
            )
            .bind(id)
            .bind(user_id)
            .bind(email)
            .bind(token_hash)
            .bind(expires_at)
            .bind(now)
            .fetch_one(&mut *transaction)
            .await?;
            transaction.commit().await?;
            Ok((raw_token, token))
        }
        DbPool::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE user_id = $2 AND used_at IS NULL",
            )
            .bind(now)
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;

            let token = sqlx::query_as::<_, EmailVerificationToken>(
                "INSERT INTO email_verification_tokens
                 (id, user_id, email, token_hash, expires_at, used_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, NULL, $6)
                 RETURNING id, user_id, email, token_hash, expires_at, used_at, created_at",
            )
            .bind(id)
            .bind(user_id)
            .bind(email)
            .bind(token_hash)
            .bind(expires_at)
            .bind(now)
            .fetch_one(&mut *transaction)
            .await?;
            transaction.commit().await?;
            Ok((raw_token, token))
        }
    }
}

pub async fn issue_and_enqueue(
    pool: &DbPool,
    user_id: Uuid,
    email: &EmailAddress,
    expires_at: DateTime<Utc>,
    frontend_base_url: &str,
    cipher: &PayloadCipher,
) -> Result<(String, EmailVerificationToken), Error> {
    let raw_token = generate_token().map_err(|error| {
        Error::Protocol(format!(
            "failed to generate secure verification token: {error}"
        ))
    })?;
    let token_hash = hash_token(&raw_token);
    let id = Uuid::now_v7();
    let now = Utc::now();

    let mut verification_url = url::Url::parse(&format!(
        "{}/verify-email",
        frontend_base_url.trim_end_matches('/')
    ))
    .map_err(|error| Error::Protocol(format!("invalid frontend verification URL: {error}")))?;
    verification_url
        .query_pairs_mut()
        .append_pair("token", &raw_token);

    let message = EmailMessage {
        to: email.clone(),
        locale: Locale::default(),
        template: EmailTemplate::EmailVerification {
            verification_url: verification_url.to_string(),
        },
    };
    let payload = cipher
        .encrypt(&message)
        .map_err(|_| Error::Protocol("failed to encrypt email outbox payload".to_owned()))?;
    let idempotency_key = format!("email-verification:{id}");

    match pool {
        DbPool::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;
            sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE user_id = $2 AND used_at IS NULL",
            )
            .bind(now)
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;

            let token = sqlx::query_as::<_, EmailVerificationToken>(
                "INSERT INTO email_verification_tokens
                 (id, user_id, email, token_hash, expires_at, used_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, NULL, $6)
                 RETURNING id, user_id, email, token_hash, expires_at, used_at, created_at",
            )
            .bind(id)
            .bind(user_id)
            .bind(email)
            .bind(token_hash)
            .bind(expires_at)
            .bind(now)
            .fetch_one(&mut *transaction)
            .await?;

            sqlx::query(
                "INSERT INTO email_outbox
                 (id, payload, idempotency_key, status, attempt_count,
                  next_attempt_at, processed_at, last_error, locked_until, created_at)
                 VALUES ($1, $2, $3, 'pending', 0, $4, NULL, NULL, NULL, $5)",
            )
            .bind(id)
            .bind(payload)
            .bind(idempotency_key)
            .bind(now)
            .bind(now)
            .execute(&mut *transaction)
            .await?;

            transaction.commit().await?;
            Ok((raw_token, token))
        }
        DbPool::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE user_id = $2 AND used_at IS NULL",
            )
            .bind(now)
            .bind(user_id)
            .execute(&mut *transaction)
            .await?;

            let token = sqlx::query_as::<_, EmailVerificationToken>(
                "INSERT INTO email_verification_tokens
                 (id, user_id, email, token_hash, expires_at, used_at, created_at)
                 VALUES ($1, $2, $3, $4, $5, NULL, $6)
                 RETURNING id, user_id, email, token_hash, expires_at, used_at, created_at",
            )
            .bind(id)
            .bind(user_id)
            .bind(email)
            .bind(token_hash)
            .bind(expires_at)
            .bind(now)
            .fetch_one(&mut *transaction)
            .await?;

            sqlx::query(
                "INSERT INTO email_outbox
                 (id, payload, idempotency_key, status, attempt_count,
                  next_attempt_at, processed_at, last_error, locked_until, created_at)
                 VALUES ($1, $2, $3, 'pending', 0, $4, NULL, NULL, NULL, $5)",
            )
            .bind(id)
            .bind(payload)
            .bind(idempotency_key)
            .bind(now)
            .bind(now)
            .execute(&mut *transaction)
            .await?;

            transaction.commit().await?;
            Ok((raw_token, token))
        }
    }
}

pub async fn verify(pool: &DbPool, raw_token: &str) -> Result<bool, Error> {
    if raw_token.len() != 64 || !raw_token.as_bytes().iter().all(u8::is_ascii_hexdigit) {
        return Ok(false);
    }

    let token_hash = hash_token(raw_token);
    let now = Utc::now();
    match pool {
        DbPool::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;
            let token = sqlx::query_as::<_, EmailVerificationToken>(
                "SELECT id, user_id, email, token_hash, expires_at, used_at, created_at
                 FROM email_verification_tokens
                 WHERE token_hash = $1",
            )
            .bind(&token_hash)
            .fetch_optional(&mut *transaction)
            .await?;

            let Some(token) = token else {
                transaction.rollback().await?;
                return Ok(false);
            };
            if token.used_at.is_some() || now >= token.expires_at {
                transaction.rollback().await?;
                return Ok(false);
            }

            let email_matches = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM users
                 WHERE id = $1 AND email = $2",
            )
            .bind(token.user_id)
            .bind(&token.email)
            .fetch_one(&mut *transaction)
            .await?
                == 1;
            if !email_matches {
                transaction.rollback().await?;
                return Ok(false);
            }

            let consumed = sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE id = $2 AND used_at IS NULL
                   AND julianday(expires_at) > julianday($1)",
            )
            .bind(now)
            .bind(token.id)
            .execute(&mut *transaction)
            .await?;
            if consumed.rows_affected() != 1 {
                transaction.rollback().await?;
                return Ok(false);
            }

            sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE user_id = $2 AND used_at IS NULL",
            )
            .bind(now)
            .bind(token.user_id)
            .execute(&mut *transaction)
            .await?;

            let activated = sqlx::query(
                "UPDATE users
                 SET email_verified = TRUE, updated_at = $1
                 WHERE id = $2 AND email = $3",
            )
            .bind(now)
            .bind(token.user_id)
            .bind(&token.email)
            .execute(&mut *transaction)
            .await?;
            if activated.rows_affected() != 1 {
                transaction.rollback().await?;
                return Ok(false);
            }

            transaction.commit().await?;
            return Ok(true);
        }
        DbPool::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            let token = sqlx::query_as::<_, EmailVerificationToken>(
                "SELECT id, user_id, email, token_hash, expires_at, used_at, created_at
                 FROM email_verification_tokens
                 WHERE token_hash = $1",
            )
            .bind(&token_hash)
            .fetch_optional(&mut *transaction)
            .await?;

            let Some(token) = token else {
                transaction.rollback().await?;
                return Ok(false);
            };
            if token.used_at.is_some() || now >= token.expires_at {
                transaction.rollback().await?;
                return Ok(false);
            }

            let email_matches = sqlx::query_scalar::<_, i64>(
                "SELECT COUNT(*) FROM users
                 WHERE id = $1 AND email = $2",
            )
            .bind(token.user_id)
            .bind(&token.email)
            .fetch_one(&mut *transaction)
            .await?
                == 1;
            if !email_matches {
                transaction.rollback().await?;
                return Ok(false);
            }

            let consumed = sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE id = $2 AND used_at IS NULL
                   AND expires_at > $1",
            )
            .bind(now)
            .bind(token.id)
            .execute(&mut *transaction)
            .await?;
            if consumed.rows_affected() != 1 {
                transaction.rollback().await?;
                return Ok(false);
            }

            sqlx::query(
                "UPDATE email_verification_tokens
                 SET used_at = $1
                 WHERE user_id = $2 AND used_at IS NULL",
            )
            .bind(now)
            .bind(token.user_id)
            .execute(&mut *transaction)
            .await?;

            let activated = sqlx::query(
                "UPDATE users
                 SET email_verified = TRUE, updated_at = $1
                 WHERE id = $2 AND email = $3",
            )
            .bind(now)
            .bind(token.user_id)
            .bind(&token.email)
            .execute(&mut *transaction)
            .await?;
            if activated.rows_affected() != 1 {
                transaction.rollback().await?;
                return Ok(false);
            }

            transaction.commit().await?;
            return Ok(true);
        }
    }
}
