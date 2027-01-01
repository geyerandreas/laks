mod support;

use chrono::Utc;
use laks_common::{email_address::EmailAddress, user_name::UserName};
use laks_db::{EmailVerificationStore, UserStore, email_verification::hash_token, users};
use laks_email::outbox::PayloadCipher;
use support::TestDb;
use uuid::Uuid;

fn email() -> EmailAddress {
    EmailAddress::new_unchecked("verify@example.com")
}

async fn setup() -> Result<(tempfile::TempDir, TestDb, Uuid), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let db = support::sqlite(&temp_dir.path().join("verification.sqlite")).await?;
    let user = db
        .database
        .create_user(&users::UserCreate {
            name: UserName::new("Verification Test")?,
            email: email(),
            password: "password".to_owned(),
            is_admin: false,
        })
        .await?;
    Ok((temp_dir, db, user.id))
}

#[tokio::test]
async fn stores_hash_only_and_verifies_successfully() -> Result<(), Box<dyn std::error::Error>> {
    let (_temp_dir, db, user_id) = setup().await?;
    let (raw, token) = db
        .database
        .issue_verification_token(user_id, &email(), Utc::now() + chrono::Duration::hours(24))
        .await?;
    let stored_hash: String = db
        .scalar(
            "SELECT token_hash FROM email_verification_tokens WHERE id = $1",
            vec![token.id.into()],
        )
        .await?;
    assert_eq!(stored_hash, hash_token(&raw));
    assert_ne!(stored_hash, raw);
    assert!(db.database.verify_email_token(&raw).await?);
    assert!(!db.database.verify_email_token(&raw).await?);
    assert!(db.database.get_user(&user_id).await?.email_verified);
    Ok(())
}

#[tokio::test]
async fn unknown_malformed_and_expired_tokens_are_invalid() -> Result<(), Box<dyn std::error::Error>>
{
    let (_temp_dir, db, user_id) = setup().await?;
    assert!(!db.database.verify_email_token("not-a-token").await?);
    assert!(!db.database.verify_email_token(&"a".repeat(64)).await?);
    let (expired_raw, _) = db
        .database
        .issue_verification_token(user_id, &email(), Utc::now() - chrono::Duration::seconds(1))
        .await?;
    assert!(!db.database.verify_email_token(&expired_raw).await?);
    Ok(())
}

#[tokio::test]
async fn concurrent_duplicate_requests_have_one_success() -> Result<(), Box<dyn std::error::Error>>
{
    let (_temp_dir, db, user_id) = setup().await?;
    let (raw, _) = db
        .database
        .issue_verification_token(user_id, &email(), Utc::now() + chrono::Duration::hours(1))
        .await?;
    let verify = || {
        let database = db.database.clone();
        let raw = raw.clone();
        tokio::spawn(async move { database.verify_email_token(&raw).await })
    };
    let (first, second) = (verify(), verify());
    let results = (first.await??, second.await??);
    assert_eq!(u32::from(results.0) + u32::from(results.1), 1);
    Ok(())
}

#[tokio::test]
async fn email_change_mismatch_and_older_tokens_are_invalid()
-> Result<(), Box<dyn std::error::Error>> {
    let (_temp_dir, db, user_id) = setup().await?;
    let expires_at = Utc::now() + chrono::Duration::hours(1);
    let (old_raw, _) = db
        .database
        .issue_verification_token(user_id, &email(), expires_at)
        .await?;
    let (new_raw, _) = db
        .database
        .issue_verification_token(user_id, &email(), expires_at)
        .await?;
    assert!(!db.database.verify_email_token(&old_raw).await?);
    db.database
        .update_user(
            &user_id,
            &users::UserUpdate {
                name: None,
                email: Some(EmailAddress::new_unchecked("changed@example.com")),
                is_admin: None,
            },
        )
        .await?;
    assert!(!db.database.verify_email_token(&new_raw).await?);
    Ok(())
}

#[tokio::test]
async fn verification_and_outbox_are_stored_in_one_commit() -> Result<(), Box<dyn std::error::Error>>
{
    let (_temp_dir, db, user_id) = setup().await?;
    let (raw, token) = db
        .database
        .issue_and_enqueue_verification(
            user_id,
            &email(),
            Utc::now() + chrono::Duration::hours(24),
            &url::Url::parse("https://app.example.com").unwrap(),
            &PayloadCipher::generate(),
        )
        .await?;

    let key = format!("email-verification:{}", token.id);
    let count: i64 = db
        .scalar(
            "SELECT COUNT(*) FROM email_outbox WHERE idempotency_key = $1",
            vec![key.clone().into()],
        )
        .await?;
    assert_eq!(count, 1);

    let stored_payload: String = db
        .scalar(
            "SELECT payload FROM email_outbox WHERE idempotency_key = $1",
            vec![key.into()],
        )
        .await?;
    assert!(!stored_payload.contains(&raw));
    Ok(())
}
