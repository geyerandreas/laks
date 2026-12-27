use crate::error::Result;
use chrono::{DateTime, Utc};
use laks_auth::password::hash_password;
use laks_common::email_address::EmailAddress;
use laks_common::user_name::UserName;
use laks_settings::database::DbPool;
use laks_settings::setup::Setup;
use sqlx::{Error, FromRow};
use uuid::Uuid;

#[derive(Clone, Debug, FromRow)]
pub struct User {
    pub id: Uuid,
    pub email: EmailAddress,
    pub name: UserName,
    pub email_verified: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub is_admin: bool,
}

#[derive(Clone, FromRow)]
pub struct Session {
    pub id: Uuid,
    pub user_id: Uuid,
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl std::fmt::Debug for Session {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Session")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("ip_address", &self.ip_address)
            .field("user_agent", &self.user_agent)
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

#[derive(FromRow)]
pub struct Account {
    pub id: Uuid,
    pub user_id: Uuid,
    pub account_id: String,
    pub provider_id: String,
    pub access_token: Option<String>,
    pub refresh_token: Option<String>,
    pub access_token_expires_at: Option<DateTime<Utc>>,
    pub refresh_token_expires_at: Option<DateTime<Utc>>,
    pub scope: Option<String>,
    pub id_token: Option<String>,
    pub password: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl std::fmt::Debug for Account {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Account")
            .field("id", &self.id)
            .field("user_id", &self.user_id)
            .field("account_id", &self.account_id)
            .field("provider_id", &self.provider_id)
            .field(
                "access_token",
                &self.access_token.as_ref().map(|_| "<redacted>"),
            )
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("access_token_expires_at", &self.access_token_expires_at)
            .field("refresh_token_expires_at", &self.refresh_token_expires_at)
            .field("scope", &self.scope)
            .field("id_token", &self.id_token.as_ref().map(|_| "<redacted>"))
            .field("password", &self.password.as_ref().map(|_| "<redacted>"))
            .field("created_at", &self.created_at)
            .field("updated_at", &self.updated_at)
            .finish()
    }
}

#[derive(Debug, FromRow)]
pub struct Verification {
    pub id: Uuid,
    pub identifier: String,
    pub value: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
pub struct AuthCredentials {
    pub user_id: Uuid,
    pub account_id: Uuid,
    pub password_hash: String,
}

impl std::fmt::Debug for AuthCredentials {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("AuthCredentials")
            .field("user_id", &self.user_id)
            .field("account_id", &self.account_id)
            .field("password_hash", &"<redacted>")
            .finish()
    }
}

pub enum OAuthUser {
    Authenticated(User),
    EmailInUse,
}

pub struct UserCreate {
    pub name: UserName,
    pub email: EmailAddress,
    pub password: String,
    pub is_admin: bool,
}

impl std::fmt::Debug for UserCreate {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("UserCreate")
            .field("name", &self.name)
            .field("email", &self.email)
            .field("password", &"<redacted>")
            .field("is_admin", &self.is_admin)
            .finish()
    }
}

pub struct UserUpdate {
    pub name: Option<UserName>,
    pub email: Option<EmailAddress>,
    pub is_admin: Option<bool>,
}

impl From<Setup> for UserCreate {
    fn from(value: Setup) -> Self {
        Self {
            email: value.admin_email,
            name: value.admin_name,
            password: value.admin_password,
            is_admin: true,
        }
    }
}

pub async fn get(pool: &DbPool, id: &Uuid) -> Result<User, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, created_at, updated_at, is_admin
                   FROM users WHERE id = $1"#,
            )
            .bind(id)
            .fetch_one(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, created_at, updated_at, is_admin
                   FROM users WHERE id = $1"#,
            )
            .bind(id)
            .fetch_one(pool)
            .await
        }
    }
}

pub async fn get_by_email(pool: &DbPool, email: &EmailAddress) -> Result<Option<User>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, created_at, updated_at, is_admin
                   FROM users WHERE email = $1"#,
            )
            .bind(email)
            .fetch_optional(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, created_at, updated_at, is_admin
                   FROM users WHERE email = $1"#,
            )
            .bind(email)
            .fetch_optional(pool)
            .await
        }
    }
}

/// Fetch local password credentials by email.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_auth_credentials_by_email(
    pool: &DbPool,
    email: &EmailAddress,
) -> Result<Option<AuthCredentials>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, AuthCredentials>(
                "SELECT u.id AS user_id, a.id AS account_id, a.password AS password_hash
                 FROM users AS u
                 JOIN accounts AS a ON a.user_id = u.id
                 WHERE u.email = $1 AND a.provider_id = 'credential' AND a.password IS NOT NULL",
            )
            .bind(email)
            .fetch_optional(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, AuthCredentials>(
                "SELECT u.id AS user_id, a.id AS account_id, a.password AS password_hash
                 FROM users AS u
                 JOIN accounts AS a ON a.user_id = u.id
                 WHERE u.email = $1 AND a.provider_id = 'credential' AND a.password IS NOT NULL",
            )
            .bind(email)
            .fetch_optional(pool)
            .await
        }
    }
}

/// Fetch local password credentials for a user.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_auth_credentials_by_id(
    pool: &DbPool,
    id: &Uuid,
) -> Result<Option<AuthCredentials>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, AuthCredentials>(
                "SELECT user_id, id AS account_id, password AS password_hash
                 FROM accounts
                 WHERE user_id = $1 AND provider_id = 'credential' AND password IS NOT NULL",
            )
            .bind(id)
            .fetch_optional(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, AuthCredentials>(
                "SELECT user_id, id AS account_id, password AS password_hash
                 FROM accounts
                 WHERE user_id = $1 AND provider_id = 'credential' AND password IS NOT NULL",
            )
            .bind(id)
            .fetch_optional(pool)
            .await
        }
    }
}

/// Find or create a GitHub-backed user without linking by email.
///
/// # Errors
/// Returns an error if a database operation fails.
pub async fn get_or_create_oauth_user(
    pool: &DbPool,
    provider_id: &str,
    provider_account_id: &str,
    email: &EmailAddress,
    name: &UserName,
) -> Result<OAuthUser, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            if let Some(user) =
                get_user_by_provider_account(pool, provider_id, provider_account_id).await?
            {
                return Ok(OAuthUser::Authenticated(user));
            }

            let mut transaction = pool.begin().await?;
            let user_id = random_id();
            let user = sqlx::query_as::<_, User>(
                "INSERT INTO users
                 (id, name, email, email_verified, created_at, updated_at)
                 VALUES ($1, $2, $3, TRUE, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                 ON CONFLICT(email) DO NOTHING
                 RETURNING id, email, name, email_verified, created_at, updated_at, is_admin",
            )
            .bind(user_id)
            .bind(name)
            .bind(email)
            .fetch_optional(&mut *transaction)
            .await?;

            let Some(user) = user else {
                transaction.rollback().await?;
                return Ok(OAuthUser::EmailInUse);
            };

            let account_id = random_id();
            let account_insert = sqlx::query(
                "INSERT INTO accounts
                 (id, user_id, account_id, provider_id, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                 ON CONFLICT(provider_id, account_id) DO NOTHING",
            )
            .bind(account_id)
            .bind(user.id)
            .bind(provider_account_id)
            .bind(provider_id)
            .execute(&mut *transaction)
            .await?;

            if account_insert.rows_affected() == 0 {
                transaction.rollback().await?;
                return get_user_by_provider_account(pool, provider_id, provider_account_id)
                    .await?
                    .map(OAuthUser::Authenticated)
                    .ok_or_else(|| {
                        Error::Protocol(
                            "OAuth account appeared concurrently but could not be fetched"
                                .to_owned(),
                        )
                    });
            }

            transaction.commit().await?;
            Ok(OAuthUser::Authenticated(user))
        }
        DbPool::Postgres(pool) => {
            if let Some(user) =
                get_user_by_provider_account_pg(pool, provider_id, provider_account_id).await?
            {
                return Ok(OAuthUser::Authenticated(user));
            }

            let mut transaction = pool.begin().await?;
            let user_id = random_id();
            let user = sqlx::query_as::<_, User>(
                "INSERT INTO users
                 (id, name, email, email_verified, created_at, updated_at)
                 VALUES ($1, $2, $3, TRUE, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                 ON CONFLICT(email) DO NOTHING
                 RETURNING id, email, name, email_verified, created_at, updated_at, is_admin",
            )
            .bind(user_id)
            .bind(name)
            .bind(email)
            .fetch_optional(&mut *transaction)
            .await?;

            let Some(user) = user else {
                transaction.rollback().await?;
                return Ok(OAuthUser::EmailInUse);
            };

            let account_id = random_id();
            let account_insert = sqlx::query(
                "INSERT INTO accounts
                 (id, user_id, account_id, provider_id, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, CURRENT_TIMESTAMP, CURRENT_TIMESTAMP)
                 ON CONFLICT(provider_id, account_id) DO NOTHING",
            )
            .bind(account_id)
            .bind(user.id)
            .bind(provider_account_id)
            .bind(provider_id)
            .execute(&mut *transaction)
            .await?;

            if account_insert.rows_affected() == 0 {
                transaction.rollback().await?;
                return get_user_by_provider_account_pg(pool, provider_id, provider_account_id)
                    .await?
                    .map(OAuthUser::Authenticated)
                    .ok_or_else(|| {
                        Error::Protocol(
                            "OAuth account appeared concurrently but could not be fetched"
                                .to_owned(),
                        )
                    });
            }

            transaction.commit().await?;
            Ok(OAuthUser::Authenticated(user))
        }
    }
}

async fn get_user_by_provider_account(
    pool: &sqlx::SqlitePool,
    provider_id: &str,
    provider_account_id: &str,
) -> Result<Option<User>, Error> {
    sqlx::query_as::<_, User>(
        "SELECT u.id, u.email, u.name, u.email_verified, u.created_at, u.updated_at, u.is_admin
         FROM users AS u
         JOIN accounts AS a ON a.user_id = u.id
         WHERE a.provider_id = $1 AND a.account_id = $2",
    )
    .bind(provider_id)
    .bind(provider_account_id)
    .fetch_optional(pool)
    .await
}

async fn get_user_by_provider_account_pg(
    pool: &sqlx::PgPool,
    provider_id: &str,
    provider_account_id: &str,
) -> Result<Option<User>, Error> {
    sqlx::query_as::<_, User>(
        "SELECT u.id, u.email, u.name, u.email_verified, u.created_at, u.updated_at, u.is_admin
         FROM users AS u
         JOIN accounts AS a ON a.user_id = u.id
         WHERE a.provider_id = $1 AND a.account_id = $2",
    )
    .bind(provider_id)
    .bind(provider_account_id)
    .fetch_optional(pool)
    .await
}

/// Insert a user and their credential account atomically.
///
/// # Errors
/// Returns an error if password hashing or either database insert fails.
pub async fn create(pool: &DbPool, user: &UserCreate) -> Result<User> {
    let password_hash = hash_password(&user.password)?;
    let user_id = random_id();
    let account_id = random_id();
    let now = Utc::now();

    match pool {
        DbPool::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;
            let created_user = sqlx::query_as::<_, User>(
                "INSERT INTO users (id, name, email, email_verified, created_at, updated_at, is_admin)
                   VALUES ($1, $2, $3, FALSE, $4, $4, $5)
                   RETURNING id, email, name, email_verified, created_at, updated_at, is_admin",
            )
            .bind(&user_id)
            .bind(&user.name)
            .bind(&user.email)
            .bind(now)
            .bind(user.is_admin)
            .fetch_one(&mut *transaction)
            .await?;

            sqlx::query(
                "INSERT INTO accounts
                 (id, user_id, account_id, provider_id, password, created_at, updated_at)
                 VALUES ($1, $2, $2, 'credential', $3, $4, $4)",
            )
            .bind(account_id)
            .bind(&user_id)
            .bind(password_hash)
            .bind(now)
            .execute(&mut *transaction)
            .await?;

            transaction.commit().await?;
            Ok(created_user)
        }
        DbPool::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            let created_user = sqlx::query_as::<_, User>(
                "INSERT INTO users (id, name, email, email_verified, created_at, updated_at, is_admin)
                   VALUES ($1, $2, $3, FALSE, $4, $4, $5)
                   RETURNING id, email, name, email_verified, created_at, updated_at, is_admin",
            )
            .bind(&user_id)
            .bind(&user.name)
            .bind(&user.email)
            .bind(now)
            .bind(user.is_admin)
            .fetch_one(&mut *transaction)
            .await?;

            sqlx::query(
                "INSERT INTO accounts
                 (id, user_id, account_id, provider_id, password, created_at, updated_at)
                 VALUES ($1, $2, $2, 'credential', $3, $4, $4)",
            )
            .bind(account_id)
            .bind(&user_id)
            .bind(password_hash)
            .bind(now)
            .execute(&mut *transaction)
            .await?;

            transaction.commit().await?;
            Ok(created_user)
        }
    }
}

/// Insert a persistent session for a user.
///
/// # Errors
/// Returns an error if the database insert fails.
pub async fn create_session(
    pool: &DbPool,
    user_id: &Uuid,
    token: &str,
    expires_at: DateTime<Utc>,
    ip_address: Option<&str>,
    user_agent: Option<&str>,
) -> Result<Session, Error> {
    let id = random_id();
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, Session>(
                "INSERT INTO sessions
                 (id, user_id, token, expires_at, ip_address, user_agent)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 RETURNING id, user_id, token, expires_at, ip_address, user_agent, created_at, updated_at",
            )
            .bind(id)
            .bind(user_id)
            .bind(token)
            .bind(expires_at)
            .bind(ip_address)
            .bind(user_agent)
            .fetch_one(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, Session>(
                "INSERT INTO sessions
                 (id, user_id, token, expires_at, ip_address, user_agent)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 RETURNING id, user_id, token, expires_at, ip_address, user_agent, created_at, updated_at",
            )
            .bind(id)
            .bind(user_id)
            .bind(token)
            .bind(expires_at)
            .bind(ip_address)
            .bind(user_agent)
            .fetch_one(pool)
            .await
        }
    }
}

/// Fetch a non-expired session by its bearer token.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_session_by_token(pool: &DbPool, token: &str) -> Result<Option<Session>, Error> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as::<_, Session>(
            "SELECT id, user_id, token, expires_at, ip_address, user_agent, created_at, updated_at
                 FROM sessions
                 WHERE token = $1 AND julianday(expires_at) > julianday('now')",
        )
        .bind(token)
        .fetch_optional(pool)
        .await,
        DbPool::Postgres(pool) => sqlx::query_as::<_, Session>(
            "SELECT id, user_id, token, expires_at, ip_address, user_agent, created_at, updated_at
                 FROM sessions
                 WHERE token = $1 AND expires_at > CURRENT_TIMESTAMP",
        )
        .bind(token)
        .fetch_optional(pool)
        .await,
    }
}

/// Delete one session by ID.
///
/// # Errors
/// Returns an error if the database operation fails.
pub async fn delete_session(pool: &DbPool, id: &Uuid) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let result = sqlx::query("DELETE FROM sessions WHERE id = $1")
                .bind(id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
        DbPool::Postgres(pool) => {
            let result = sqlx::query("DELETE FROM sessions WHERE id = $1")
                .bind(id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
    }
}

/// Replace a password and revoke every session in one transaction.
///
/// # Errors
/// Returns an error if the update or session deletion fails.
pub async fn update_password_and_revoke_sessions(
    pool: &DbPool,
    user_id: &Uuid,
    account_id: &Uuid,
    current_password_hash: &str,
    password_hash: &str,
) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;
            let result = sqlx::query(
                "UPDATE accounts
                 SET password = $1, updated_at = CURRENT_TIMESTAMP
                 WHERE id = $2 AND user_id = $3 AND password = $4",
            )
            .bind(password_hash)
            .bind(account_id)
            .bind(user_id)
            .bind(current_password_hash)
            .execute(&mut *transaction)
            .await?;

            if result.rows_affected() == 0 {
                transaction.rollback().await?;
                return Ok(false);
            }

            sqlx::query("DELETE FROM sessions WHERE user_id = $1")
                .bind(user_id)
                .execute(&mut *transaction)
                .await?;
            transaction.commit().await?;
            Ok(true)
        }
        DbPool::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            let result = sqlx::query(
                "UPDATE accounts
                 SET password = $1, updated_at = CURRENT_TIMESTAMP
                 WHERE id = $2 AND user_id = $3 AND password = $4",
            )
            .bind(password_hash)
            .bind(account_id)
            .bind(user_id)
            .bind(current_password_hash)
            .execute(&mut *transaction)
            .await?;

            if result.rows_affected() == 0 {
                transaction.rollback().await?;
                return Ok(false);
            }

            sqlx::query("DELETE FROM sessions WHERE user_id = $1")
                .bind(user_id)
                .execute(&mut *transaction)
                .await?;
            transaction.commit().await?;
            Ok(true)
        }
    }
}

/// List all users.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_all(pool: &DbPool) -> Result<Vec<User>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, created_at, updated_at, is_admin
                   FROM users"#,
            )
            .fetch_all(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, created_at, updated_at, is_admin
                   FROM users"#,
            )
            .fetch_all(pool)
            .await
        }
    }
}

/// Update mutable profile fields for a user.
///
/// # Errors
/// Returns an error if the database update fails.
pub async fn update(pool: &DbPool, id: &Uuid, user: &UserUpdate) -> Result<User, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let mut transaction = pool.begin().await?;
            let old_email =
                sqlx::query_scalar::<_, EmailAddress>("SELECT email FROM users WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut *transaction)
                    .await?
                    .ok_or(Error::RowNotFound)?;

            let email_changed = user
                .email
                .as_ref()
                .is_some_and(|email| email.as_ref() != old_email.as_ref());

            let updated = sqlx::query_as::<_, User>(
                "UPDATE users
                   SET name = COALESCE($1, name),
                       email = COALESCE($2, email),
                       email_verified = CASE WHEN $5 THEN FALSE ELSE email_verified END,
                       is_admin = COALESCE($3, is_admin),
                       updated_at = CURRENT_TIMESTAMP
                   WHERE id = $4
                   RETURNING id, email, name, email_verified, created_at, updated_at, is_admin",
            )
            .bind(&user.name)
            .bind(&user.email)
            .bind(user.is_admin)
            .bind(id)
            .bind(email_changed)
            .fetch_one(&mut *transaction)
            .await?;

            if email_changed {
                sqlx::query(
                    "UPDATE email_verification_tokens
                     SET used_at = CURRENT_TIMESTAMP
                     WHERE user_id = $1 AND used_at IS NULL",
                )
                .bind(id)
                .execute(&mut *transaction)
                .await?;
            }

            transaction.commit().await?;
            Ok(updated)
        }
        DbPool::Postgres(pool) => {
            let mut transaction = pool.begin().await?;
            let old_email =
                sqlx::query_scalar::<_, EmailAddress>("SELECT email FROM users WHERE id = $1")
                    .bind(id)
                    .fetch_optional(&mut *transaction)
                    .await?
                    .ok_or(Error::RowNotFound)?;

            let email_changed = user
                .email
                .as_ref()
                .is_some_and(|email| email.as_ref() != old_email.as_ref());

            let updated = sqlx::query_as::<_, User>(
                "UPDATE users
                   SET name = COALESCE($1, name),
                       email = COALESCE($2, email),
                       email_verified = CASE WHEN $5 THEN FALSE ELSE email_verified END,
                       is_admin = COALESCE($3, is_admin),
                       updated_at = CURRENT_TIMESTAMP
                   WHERE id = $4
                   RETURNING id, email, name, email_verified, created_at, updated_at, is_admin",
            )
            .bind(&user.name)
            .bind(&user.email)
            .bind(user.is_admin)
            .bind(id)
            .bind(email_changed)
            .fetch_one(&mut *transaction)
            .await?;

            if email_changed {
                sqlx::query(
                    "UPDATE email_verification_tokens
                     SET used_at = CURRENT_TIMESTAMP
                     WHERE user_id = $1 AND used_at IS NULL",
                )
                .bind(id)
                .execute(&mut *transaction)
                .await?;
            }

            transaction.commit().await?;
            Ok(updated)
        }
    }
}

/// Delete a user. Related sessions, accounts, and API tokens cascade.
///
/// # Errors
/// Returns an error if the database operation fails.
pub async fn delete(pool: &DbPool, id: &Uuid) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let result = sqlx::query("DELETE FROM users WHERE id = $1")
                .bind(id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
        DbPool::Postgres(pool) => {
            let result = sqlx::query("DELETE FROM users WHERE id = $1")
                .bind(id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
    }
}

/// Check whether the identity table contains no users.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn no_user_exists(pool: &DbPool) -> Result<bool> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM users)")
            .fetch_one(pool)
            .await
            .map_err(Into::into),
        DbPool::Postgres(pool) => sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM users)")
            .fetch_one(pool)
            .await
            .map_err(Into::into),
    }
}

fn random_id() -> Uuid {
    Uuid::now_v7()
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;
    use std::str::FromStr;

    #[tokio::test]
    async fn oauth_account_is_reused_and_email_collision_is_not_linked()
    -> Result<(), Box<dyn std::error::Error>> {
        let sqlite_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        let pool = DbPool::Sqlite(sqlite_pool);
        crate::migrate(&pool).await?;

        let email = EmailAddress::from_str("oauth@example.com")?;
        let name = UserName::new("GitHub User")?;
        let first = get_or_create_oauth_user(&pool, "github", "123", &email, &name).await?;
        let first_user = match first {
            OAuthUser::Authenticated(user) => user,
            OAuthUser::EmailInUse => {
                return Err(std::io::Error::other("unexpected email conflict").into());
            }
        };

        let changed_email = EmailAddress::from_str("changed@example.com")?;
        let repeated =
            get_or_create_oauth_user(&pool, "github", "123", &changed_email, &name).await?;
        let repeated_user = match repeated {
            OAuthUser::Authenticated(user) => user,
            OAuthUser::EmailInUse => {
                return Err(
                    std::io::Error::other("existing provider account was not found").into(),
                );
            }
        };
        assert_eq!(first_user.id, repeated_user.id);

        let conflicting_email =
            get_or_create_oauth_user(&pool, "github", "456", &email, &name).await?;
        assert!(matches!(conflicting_email, OAuthUser::EmailInUse));

        Ok(())
    }
}
