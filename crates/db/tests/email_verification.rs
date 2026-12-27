use chrono::Utc;
use laks_common::email_address::EmailAddress;
use laks_db::email_verification::issue_and_enqueue;
use laks_db::email_verification::{hash_token, issue, verify};
use laks_email::outbox::PayloadCipher;
use laks_settings::database::DbPool;
use sqlx::sqlite::SqlitePoolOptions;
use uuid::Uuid;

async fn setup() -> Result<(DbPool, Uuid), Box<dyn std::error::Error>> {
    let sqlite_pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await?;
    let pool = DbPool::Sqlite(sqlite_pool);
    laks_db::migrate(&pool).await?;
    let DbPool::Sqlite(sqlite_pool) = &pool else {
        unreachable!("test pool is always sqlite")
    };
    let user_id = Uuid::now_v7();
    sqlx::query(
        "INSERT INTO users (id, name, email, email_verified)
         VALUES ($1, 'Verification Test', 'verify@example.com', FALSE)",
    )
    .bind(user_id)
    .execute(sqlite_pool)
    .await?;
    Ok((pool, user_id))
}

#[tokio::test]
async fn stores_hash_only_and_verifies_successfully() -> Result<(), Box<dyn std::error::Error>> {
    let (pool, user_id) = setup().await?;
    let (raw, token) = issue(
        &pool,
        user_id,
        &EmailAddress::new_unchecked("verify@example.com"),
        Utc::now() + chrono::Duration::hours(24),
    )
    .await?;
    let DbPool::Sqlite(sqlite_pool) = &pool else {
        unreachable!("test pool is always sqlite")
    };
    let stored_hash = sqlx::query_scalar::<_, String>(
        "SELECT token_hash FROM email_verification_tokens WHERE id = $1",
    )
    .bind(token.id)
    .fetch_one(sqlite_pool)
    .await?;
    assert_eq!(stored_hash, hash_token(&raw));
    assert_ne!(stored_hash, raw);
    assert!(verify(&pool, &raw).await?);
    assert!(!verify(&pool, &raw).await?);
    Ok(())
}

#[tokio::test]
async fn unknown_malformed_and_expired_tokens_are_invalid() -> Result<(), Box<dyn std::error::Error>>
{
    let (pool, user_id) = setup().await?;
    assert!(!verify(&pool, "not-a-token").await?);
    assert!(!verify(&pool, &"a".repeat(64)).await?);
    let (expired_raw, _) = issue(
        &pool,
        user_id,
        &EmailAddress::new_unchecked("verify@example.com"),
        Utc::now() - chrono::Duration::seconds(1),
    )
    .await?;
    assert!(!verify(&pool, &expired_raw).await?);
    Ok(())
}

#[tokio::test]
async fn concurrent_duplicate_requests_have_one_success() -> Result<(), Box<dyn std::error::Error>>
{
    let (pool, user_id) = setup().await?;
    let (raw, _) = issue(
        &pool,
        user_id,
        &EmailAddress::new_unchecked("verify@example.com"),
        Utc::now() + chrono::Duration::hours(1),
    )
    .await?;
    let first = tokio::spawn({
        let pool = pool.clone();
        let raw = raw.clone();
        async move { verify(&pool, &raw).await }
    });
    let second = tokio::spawn({
        let pool = pool.clone();
        let raw = raw.clone();
        async move { verify(&pool, &raw).await }
    });
    let results = (first.await??, second.await??);
    assert_eq!(u32::from(results.0) + u32::from(results.1), 1);
    Ok(())
}

#[tokio::test]
async fn email_change_mismatch_and_older_tokens_are_invalid()
-> Result<(), Box<dyn std::error::Error>> {
    let (pool, user_id) = setup().await?;
    let (old_raw, _) = issue(
        &pool,
        user_id,
        &EmailAddress::new_unchecked("verify@example.com"),
        Utc::now() + chrono::Duration::hours(1),
    )
    .await?;
    let (new_raw, _) = issue(
        &pool,
        user_id,
        &EmailAddress::new_unchecked("verify@example.com"),
        Utc::now() + chrono::Duration::hours(1),
    )
    .await?;
    assert!(!verify(&pool, &old_raw).await?);
    let DbPool::Sqlite(sqlite_pool) = &pool else {
        unreachable!("test pool is always sqlite")
    };
    sqlx::query(
        "UPDATE users SET email = 'changed@example.com', email_verified = FALSE WHERE id = $1",
    )
    .bind(user_id)
    .execute(sqlite_pool)
    .await?;
    assert!(!verify(&pool, &new_raw).await?);
    Ok(())
}

#[tokio::test]
async fn verification_and_outbox_are_stored_in_one_commit() -> Result<(), Box<dyn std::error::Error>>
{
    let (pool, user_id) = setup().await?;
    let cipher = PayloadCipher::generate();
    let (raw, token) = issue_and_enqueue(
        &pool,
        user_id,
        &EmailAddress::new_unchecked("verify@example.com"),
        Utc::now() + chrono::Duration::hours(24),
        "https://app.example.com",
        &cipher,
    )
    .await?;

    let DbPool::Sqlite(sqlite_pool) = &pool else {
        unreachable!("test pool is always sqlite")
    };
    let count = sqlx::query_scalar::<_, i64>(
        "SELECT COUNT(*) FROM email_outbox WHERE idempotency_key = $1",
    )
    .bind(format!("email-verification:{}", token.id))
    .fetch_one(sqlite_pool)
    .await?;
    assert_eq!(count, 1);

    let stored_payload = sqlx::query_scalar::<_, String>(
        "SELECT payload FROM email_outbox WHERE idempotency_key = $1",
    )
    .bind(format!("email-verification:{}", token.id))
    .fetch_one(sqlite_pool)
    .await?;
    assert!(!stored_payload.contains(&raw));
    Ok(())
}
