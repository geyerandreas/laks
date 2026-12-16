use crate::error::Result;
use chrono::{DateTime, Utc};
use laks_auth::password::hash_password;
use laks_common::email_address::EmailAddress;
use laks_common::user_name::UserName;
use laks_settings::database::DbPool;
use laks_settings::setup::Setup;
use sqlx::{Error, FromRow};

#[derive(Clone, Debug, FromRow)]
pub struct User {
    pub id: String,
    pub email: EmailAddress,
    pub name: UserName,
    pub email_verified: bool,
    pub image: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub is_admin: bool,
}

#[derive(Clone, Debug, FromRow)]
pub struct Session {
    pub id: String,
    pub user_id: String,
    pub token: String,
    pub expires_at: DateTime<Utc>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, FromRow)]
pub struct Account {
    pub id: String,
    pub user_id: String,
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

#[derive(Debug, FromRow)]
pub struct Verification {
    pub id: String,
    pub identifier: String,
    pub value: String,
    pub expires_at: DateTime<Utc>,
    pub created_at: Option<DateTime<Utc>>,
    pub updated_at: Option<DateTime<Utc>>,
}

#[derive(Debug, FromRow)]
pub struct AuthCredentials {
    pub user_id: String,
    pub account_id: String,
    pub password_hash: String,
}

#[derive(Debug)]
pub struct UserCreate {
    pub name: UserName,
    pub email: EmailAddress,
    pub password: String,
    pub is_admin: bool,
}

#[derive(Debug)]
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

pub async fn get(pool: &DbPool, id: &str) -> Result<User, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>(
                r#"SELECT id, email, name, email_verified, image, created_at, updated_at, is_admin
                   FROM users WHERE id = $1"#,
            )
            .bind(id)
            .fetch_one(pool)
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
    email: &str,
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
    }
}

/// Fetch local password credentials for a user.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_auth_credentials_by_id(
    pool: &DbPool,
    id: &str,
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
    }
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
                "INSERT INTO users (id, name, email, email_verified, image, created_at, updated_at, is_admin)
                   VALUES ($1, $2, $3, FALSE, NULL, $4, $4, $5)
                   RETURNING id, email, name, email_verified, image, created_at, updated_at, is_admin",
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
    user_id: &str,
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
    }
}

/// Delete one session by ID.
///
/// # Errors
/// Returns an error if the database operation fails.
pub async fn delete_session(pool: &DbPool, id: &str) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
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
    user_id: &str,
    account_id: &str,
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
                r#"SELECT id, email, name, email_verified, image, created_at, updated_at, is_admin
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
pub async fn update(pool: &DbPool, id: &str, user: &UserUpdate) -> Result<User, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>(
                "UPDATE users
                   SET name = COALESCE($1, name),
                       email = COALESCE($2, email),
                       is_admin = COALESCE($3, is_admin),
                       updated_at = CURRENT_TIMESTAMP
                   WHERE id = $4
                   RETURNING id, email, name, email_verified, image, created_at, updated_at, is_admin",
            )
            .bind(&user.name)
            .bind(&user.email)
            .bind(user.is_admin)
            .bind(id)
            .fetch_one(pool)
            .await
        }
    }
}

/// Delete a user. Related sessions, accounts, and API tokens cascade.
///
/// # Errors
/// Returns an error if the database operation fails.
pub async fn delete(pool: &DbPool, id: &str) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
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
    }
}

fn random_id() -> String {
    hex::encode(rand::random::<[u8; 16]>())
}
