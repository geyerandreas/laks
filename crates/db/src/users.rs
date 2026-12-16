use crate::error::Result;
use laks_auth::password::hash_password;
use laks_common::email_address::EmailAddress;
use laks_common::user_name::UserName;
use laks_settings::database::DbPool;
use laks_settings::setup::Setup;
use sqlx::Error;
use sqlx::prelude::*;

#[derive(Debug, FromRow)]
pub struct User {
    pub id: i32,
    pub email: EmailAddress,
    pub name: UserName,
    pub password_hash: String,
    pub is_admin: bool,
    pub auth_version: i64,
}

#[derive(Debug, FromRow)]
pub struct AuthCredentials {
    pub id: i32,
    pub password_hash: String,
    pub auth_version: i64,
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

pub async fn get(pool: &DbPool, id: i32) -> Result<User, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = $1")
                .bind(id)
                .fetch_one(pool)
                .await
        }
    }
}

/// Fetch authentication credentials for the account with the given email address.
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
                "SELECT id, password_hash, auth_version FROM users WHERE email = $1",
            )
            .bind(email)
            .fetch_optional(pool)
            .await
        }
    }
}

/// Fetch authentication credentials for the account with the given ID.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_auth_credentials_by_id(
    pool: &DbPool,
    id: i32,
) -> Result<Option<AuthCredentials>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, AuthCredentials>(
                "SELECT id, password_hash, auth_version FROM users WHERE id = $1",
            )
            .bind(id)
            .fetch_optional(pool)
            .await
        }
    }
}

/// Replace the stored password hash for the account with the given ID.
///
/// Returns `false` if the account is missing or its password hash has changed.
///
/// # Errors
/// Returns an error if the database update fails.
pub async fn update_password_hash(
    pool: &DbPool,
    id: i32,
    current_password_hash: &str,
    password_hash: &str,
) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let result = sqlx::query(
                "UPDATE users
                 SET password_hash = $1, auth_version = auth_version + 1
                 WHERE id = $2 AND password_hash = $3",
            )
            .bind(password_hash)
            .bind(id)
            .bind(current_password_hash)
            .execute(pool)
            .await?;

            Ok(result.rows_affected() > 0)
        }
    }
}

/// Return the current authentication version for a user.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_auth_version(pool: &DbPool, id: i32) -> Result<Option<i64>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_scalar("SELECT auth_version FROM users WHERE id = $1")
                .bind(id)
                .fetch_optional(pool)
                .await
        }
    }
}

/// Revoke all active sessions for the user by advancing their authentication version.
///
/// # Errors
/// Returns an error if the database update fails.
pub async fn revoke_sessions(pool: &DbPool, id: i32) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let result =
                sqlx::query("UPDATE users SET auth_version = auth_version + 1 WHERE id = $1")
                    .bind(id)
                    .execute(pool)
                    .await?;

            Ok(result.rows_affected() > 0)
        }
    }
}

pub async fn get_all(pool: &DbPool) -> Result<Vec<User>, Error> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query_as("SELECT * FROM users").fetch_all(pool).await,
    }
}

pub async fn update(pool: &DbPool, id: i32, user: &UserUpdate) -> Result<User, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, User>(
                "
                UPDATE users
                SET
                    name = COALESCE($1, name),
                    email = COALESCE($2, email),
                    is_admin = COALESCE($3, is_admin)
                WHERE id = $4
                RETURNING *",
            )
            .bind(&user.name)
            .bind(&user.email)
            .bind(&user.is_admin)
            .bind(&id)
            .fetch_one(pool)
            .await
        }
    }
}

pub async fn create(pool: &DbPool, user: &UserCreate) -> Result<User> {
    match pool {
        DbPool::Sqlite(pool) => {
            let password_hash = hash_password(&user.password)?;
            let result = sqlx::query_as::<_, User>(
                "INSERT INTO users (name, email, password_hash, is_admin)
        VALUES ($1, $2, $3, $4)
        RETURNING *",
            )
            .bind(&user.name)
            .bind(&user.email)
            .bind(&password_hash)
            .bind(&user.is_admin)
            .fetch_one(pool)
            .await?;

            Ok(result)
        }
    }
}

pub async fn no_user_exists(pool: &DbPool) -> Result<bool> {
    match pool {
        DbPool::Sqlite(pool) => {
            // SQLite returns 1 (true) if a row exists, or 0 (false) if the table is empty.
            // We negate it with NOT to directly answer "is it empty?".
            let is_empty: bool = sqlx::query_scalar("SELECT NOT EXISTS (SELECT 1 FROM users)")
                .fetch_one(pool)
                .await?;

            Ok(is_empty)
        }
    }
}
