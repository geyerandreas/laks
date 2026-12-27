use chrono::{DateTime, Utc};
use laks_settings::database::DbPool;
use sqlx::{Error, FromRow, types::Json};
use uuid::Uuid;

#[derive(Debug, FromRow)]
pub struct ApiToken {
    pub id: Uuid,
    pub user_id: Uuid,
    pub org_id: Option<String>,
    pub name: String,
    pub token_prefix: String,
    pub token_hash: String,
    pub scopes: Json<Vec<String>>,
    pub allowed_packages: Option<Json<Vec<String>>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub struct CreateToken<'a> {
    pub user_id: &'a Uuid,
    pub name: &'a str,
    pub token_prefix: &'a str,
    pub token_hash: &'a str,
    pub scopes: Vec<String>,
    pub allowed_packages: Option<Vec<String>>,
    pub expires_at: Option<DateTime<Utc>>,
}

/// Create a token record.
///
/// # Errors
/// Returns an error if the database insert fails.
pub async fn create(pool: &DbPool, request: CreateToken<'_>) -> Result<ApiToken, Error> {
    let id = Uuid::now_v7();
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, ApiToken>(
                "INSERT INTO api_tokens
                 (id, user_id, name, token_prefix, token_hash, scopes, allowed_packages, expires_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 RETURNING id, user_id, org_id, name, token_prefix, token_hash, scopes,
                           allowed_packages, expires_at, last_used_at, created_at",
            )
            .bind(id)
            .bind(request.user_id)
            .bind(request.name)
            .bind(request.token_prefix)
            .bind(request.token_hash)
            .bind(Json(request.scopes))
            .bind(request.allowed_packages.map(Json))
            .bind(request.expires_at)
            .fetch_one(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, ApiToken>(
                "INSERT INTO api_tokens
                 (id, user_id, name, token_prefix, token_hash, scopes, allowed_packages, expires_at)
                 VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
                 RETURNING id, user_id, org_id, name, token_prefix, token_hash, scopes,
                           allowed_packages, expires_at, last_used_at, created_at",
            )
            .bind(id)
            .bind(request.user_id)
            .bind(request.name)
            .bind(request.token_prefix)
            .bind(request.token_hash)
            .bind(Json(request.scopes))
            .bind(request.allowed_packages.map(Json))
            .bind(request.expires_at)
            .fetch_one(pool)
            .await
        }
    }
}

/// List tokens owned by a user.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn list_by_user(pool: &DbPool, user_id: &Uuid) -> Result<Vec<ApiToken>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, ApiToken>(
                "SELECT id, user_id, org_id, name, token_prefix, token_hash, scopes,
                        allowed_packages, expires_at, last_used_at, created_at
                 FROM api_tokens
                 WHERE user_id = $1
                 ORDER BY created_at DESC, id DESC",
            )
            .bind(user_id)
            .fetch_all(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, ApiToken>(
                "SELECT id, user_id, org_id, name, token_prefix, token_hash, scopes,
                        allowed_packages, expires_at, last_used_at, created_at
                 FROM api_tokens
                 WHERE user_id = $1
                 ORDER BY created_at DESC, id DESC",
            )
            .bind(user_id)
            .fetch_all(pool)
            .await
        }
    }
}

/// Find an active token by its digest.
///
/// # Errors
/// Returns an error if the database query fails.
pub async fn get_by_hash(pool: &DbPool, token_hash: &str) -> Result<Option<ApiToken>, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query_as::<_, ApiToken>(
                "SELECT id, user_id, org_id, name, token_prefix, token_hash, scopes,
                        allowed_packages, expires_at, last_used_at, created_at
                 FROM api_tokens
                 WHERE token_hash = $1
                   AND (expires_at IS NULL OR julianday(expires_at) > julianday('now'))",
            )
            .bind(token_hash)
            .fetch_optional(pool)
            .await
        }
        DbPool::Postgres(pool) => {
            sqlx::query_as::<_, ApiToken>(
                "SELECT id, user_id, org_id, name, token_prefix, token_hash, scopes,
                        allowed_packages, expires_at, last_used_at, created_at
                 FROM api_tokens
                 WHERE token_hash = $1
                   AND (expires_at IS NULL OR expires_at > CURRENT_TIMESTAMP)",
            )
            .bind(token_hash)
            .fetch_optional(pool)
            .await
        }
    }
}

/// Update the token's last-used timestamp.
///
/// # Errors
/// Returns an error if the database update fails.
pub async fn touch(pool: &DbPool, id: &Uuid, last_used_at: DateTime<Utc>) -> Result<(), Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            sqlx::query("UPDATE api_tokens SET last_used_at = $1 WHERE id = $2")
                .bind(last_used_at)
                .bind(id)
                .execute(pool)
                .await?;
            Ok(())
        }
        DbPool::Postgres(pool) => {
            sqlx::query("UPDATE api_tokens SET last_used_at = $1 WHERE id = $2")
                .bind(last_used_at)
                .bind(id)
                .execute(pool)
                .await?;
            Ok(())
        }
    }
}

/// Delete a token only if it belongs to the given user.
///
/// # Errors
/// Returns an error if the database deletion fails.
pub async fn delete_by_user(pool: &DbPool, id: &Uuid, user_id: &Uuid) -> Result<bool, Error> {
    match pool {
        DbPool::Sqlite(pool) => {
            let result = sqlx::query("DELETE FROM api_tokens WHERE id = $1 AND user_id = $2")
                .bind(id)
                .bind(user_id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
        DbPool::Postgres(pool) => {
            let result = sqlx::query("DELETE FROM api_tokens WHERE id = $1 AND user_id = $2")
                .bind(id)
                .bind(user_id)
                .execute(pool)
                .await?;
            Ok(result.rows_affected() > 0)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sqlx::sqlite::SqlitePoolOptions;

    #[tokio::test]
    async fn token_lifecycle_stores_hash_and_rejects_expired_or_revoked_tokens()
    -> Result<(), Box<dyn std::error::Error>> {
        let sqlite_pool = SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await?;
        let pool = DbPool::Sqlite(sqlite_pool);
        crate::migrate(&pool).await?;

        let user_id = Uuid::now_v7();
        let DbPool::Sqlite(sqlite_pool) = &pool else {
            unreachable!("test pool is always sqlite")
        };
        sqlx::query(
            "INSERT INTO users (id, name, email) VALUES ($1, 'Token User', 'token@example.com')",
        )
        .bind(user_id)
        .execute(sqlite_pool)
        .await?;

        let future = Utc::now() + chrono::Duration::days(30);
        let created = create(
            &pool,
            CreateToken {
                user_id: &user_id,
                name: "CI",
                token_prefix: "pypi_tok_ab",
                token_hash: "digest",
                scopes: vec!["packages:publish".to_owned()],
                allowed_packages: None,
                expires_at: Some(future),
            },
        )
        .await?;
        let found = get_by_hash(&pool, "digest").await?;
        assert_eq!(found.as_ref().map(|token| token.id), Some(created.id));
        assert_eq!(created.token_hash, "digest");
        assert_eq!(list_by_user(&pool, &user_id).await?.len(), 1);
        touch(&pool, &created.id, Utc::now()).await?;
        assert!(
            get_by_hash(&pool, "digest")
                .await?
                .is_some_and(|token| token.last_used_at.is_some())
        );

        let expired = create(
            &pool,
            CreateToken {
                user_id: &user_id,
                name: "Expired",
                token_prefix: "pypi_tok_old",
                token_hash: "expired-digest",
                scopes: vec!["packages:publish".to_owned()],
                allowed_packages: None,
                expires_at: Some(Utc::now() - chrono::Duration::days(1)),
            },
        )
        .await?;
        assert!(get_by_hash(&pool, "expired-digest").await?.is_none());

        assert!(!delete_by_user(&pool, &created.id, &Uuid::now_v7()).await?);
        assert!(delete_by_user(&pool, &created.id, &user_id).await?);
        assert!(get_by_hash(&pool, "digest").await?.is_none());
        assert!(delete_by_user(&pool, &expired.id, &user_id).await?);

        Ok(())
    }
}
