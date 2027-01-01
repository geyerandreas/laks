//! Shared, backend-agnostic repository contract tests.
//!
//! The same contract runs against SQLite (always) and PostgreSQL (opt-in, see
//! `support::postgres`).
mod support;

use chrono::{Duration, Utc};
use laks_common::{Version, email_address::EmailAddress, user_name::UserName};
use laks_db::{
    Database, EmailVerificationStore, RegistryStore, TokenStore, UserStore,
    registry::{NewRelease, NewReleaseFile},
    tokens::CreateToken,
    users::{User, UserCreate, UserUpdate},
};
use laks_email::outbox::{EmailOutboxStore, PayloadCipher};
use support::TestDb;

/// User lifecycle, sessions, API tokens, email verification, the email outbox
/// and the package registry catalog.
async fn run_full_contract(database: &Database) -> Result<(), Box<dyn std::error::Error>> {
    // --- users -------------------------------------------------------
    assert!(database.no_user_exists().await?);
    let email = EmailAddress::new_unchecked("contract-user@example.com");
    let created = database
        .create_user(&UserCreate {
            name: UserName::new("Contract User")?,
            email: email.clone(),
            password: "initial-password".to_owned(),
            is_admin: false,
        })
        .await?;
    assert!(!created.email_verified, "new users start unverified");
    assert!(!created.is_admin);
    assert!(!database.no_user_exists().await?);

    let fetched = database.get_user(&created.id).await?;
    assert_eq!(fetched.email.as_ref(), email.as_ref());

    let by_email = database.get_user_by_email(&email).await?;
    assert_eq!(by_email.map(|user| user.id), Some(created.id));

    let all_users = database.get_all_users().await?;
    assert!(all_users.iter().any(|user| user.id == created.id));

    // Changing the email resets verification.
    let new_email = EmailAddress::new_unchecked("contract-user-changed@example.com");
    let updated = database
        .update_user(
            &created.id,
            &UserUpdate {
                name: None,
                email: Some(new_email.clone()),
                is_admin: None,
            },
        )
        .await?;
    assert_eq!(updated.email.as_ref(), new_email.as_ref());
    assert!(!updated.email_verified);

    // --- sessions ------------------------------------------------------
    let session = database
        .create_session(
            &created.id,
            "contract-session-token",
            Utc::now() + Duration::hours(1),
            Some("127.0.0.1"),
            Some("contract-test-agent"),
        )
        .await?;
    assert!(
        database
            .get_session_by_token("contract-session-token")
            .await?
            .is_some()
    );

    let credentials = database
        .get_auth_credentials(&created.id)
        .await?
        .ok_or("expected credential account for the new user")?;
    assert_ne!(credentials.password_hash, "initial-password");

    let wrong_current = database
        .update_password_and_revoke_sessions(
            &created.id,
            &credentials.account_id,
            "not-the-current-hash",
            "new-hash",
        )
        .await?;
    assert!(!wrong_current);
    assert!(
        database
            .get_session_by_token("contract-session-token")
            .await?
            .is_some(),
        "a rejected password update must not revoke sessions"
    );

    let correct_update = database
        .update_password_and_revoke_sessions(
            &created.id,
            &credentials.account_id,
            &credentials.password_hash,
            "brand-new-hash",
        )
        .await?;
    assert!(correct_update);
    assert!(
        database
            .get_session_by_token("contract-session-token")
            .await?
            .is_none(),
        "a successful password change must revoke every existing session"
    );
    assert!(!database.delete_session(&session.id).await?);

    // --- API tokens ------------------------------------------------------
    let token = database
        .create_token(CreateToken {
            user_id: &created.id,
            name: "contract token",
            token_prefix: "pypi_tok_cc",
            token_hash: "contract-token-digest",
            scopes: vec!["packages:publish".to_owned()],
            allowed_packages: Some(vec!["example-package".to_owned()]),
            expires_at: Some(Utc::now() + Duration::days(1)),
        })
        .await?;
    let found = database
        .get_token_by_hash("contract-token-digest")
        .await?
        .ok_or("expected the token to be found")?;
    assert_eq!(found.id, token.id);
    assert_eq!(found.scopes, ["packages:publish"]);
    assert_eq!(
        found.allowed_packages,
        Some(vec!["example-package".to_owned()])
    );
    assert_eq!(database.list_tokens_by_user(&created.id).await?.len(), 1);

    // --- email verification ------------------------------------------------------
    let (raw_token, issued) = database
        .issue_and_enqueue_verification(
            created.id,
            &new_email,
            Utc::now() + Duration::hours(24),
            &url::Url::parse("https://app.example.com").unwrap(),
            &PayloadCipher::generate(),
        )
        .await?;
    assert_ne!(issued.token_hash, raw_token, "only the hash may be stored");
    assert!(database.verify_email_token(&raw_token).await?);
    assert!(
        !database.verify_email_token(&raw_token).await?,
        "a verification token must not be redeemable twice"
    );

    run_outbox_contract(database).await?;
    run_registry_contract(database).await
}

async fn run_outbox_contract(database: &Database) -> Result<(), Box<dyn std::error::Error>> {
    let lease = Duration::minutes(5);
    let entry = database
        .claim_email(lease)
        .await?
        .ok_or("expected the queued verification email")?;
    assert_eq!(entry.status, "processing");
    assert_eq!(entry.attempt_count, 1);
    assert!(database.claim_email(lease).await?.is_none());

    database
        .mark_email_retry(entry.id, Utc::now(), "boom", false)
        .await?;
    let entry = database
        .claim_email(lease)
        .await?
        .ok_or("expected the retried email")?;
    assert_eq!(entry.attempt_count, 2);
    assert_eq!(entry.last_error.as_deref(), Some("boom"));
    database.mark_email_sent(entry.id).await?;
    assert!(database.claim_email(lease).await?.is_none());

    let key = "contract-idempotency-key";
    database.enqueue_email("first", key).await?;
    database.enqueue_email("second", key).await?;
    let entry = database
        .claim_email(lease)
        .await?
        .ok_or("expected the queued email")?;
    assert_eq!(entry.payload, "first");
    assert!(database.claim_email(lease).await?.is_none());
    Ok(())
}

async fn run_registry_contract(database: &Database) -> Result<(), Box<dyn std::error::Error>> {
    let package = database.add_package("Contract_Package").await?;
    assert_eq!(package.normalized_name.as_str(), "contract-package");
    // Re-adding the same (normalized) package name must update, not duplicate.
    let package_again = database.add_package("contract-package").await?;
    assert_eq!(package_again.id, package.id);

    let release = database
        .add_release(NewRelease {
            summary: Some("summary"),
            requires_python: Some(">=3.10"),
            ..NewRelease::new(package.id, &Version::new("1.0.0")?)
        })
        .await?;
    let file = database
        .add_release_file(NewReleaseFile {
            release_id: release.id,
            filename: "contract_package-1.0.0-py3-none-any.whl",
            package_type: "bdist_wheel",
            python_version: "py3",
            abi_tag: None,
            platform_tag: None,
            size_bytes: 1024,
            sha256_digest: &"0".repeat(64),
            md5_digest: None,
            storage_path: "contract-package/contract_package-1.0.0-py3-none-any.whl",
            has_metadata: false,
            metadata_sha256: None,
        })
        .await?;
    database.add_file_downloads(file.id, 7).await?;
    database.add_file_downloads(file.id, 100).await?;

    assert_eq!(database.get_packages().await?, ["contract-package"]);
    let summaries = database.get_package_summaries().await?;
    let summary = summaries
        .iter()
        .find(|summary| summary.name == "contract-package")
        .ok_or("expected the contract package to be listed")?;
    assert_eq!(summary.latest_version.as_deref(), Some("1.0.0"));
    assert!(summary.uploaded_at.is_some());
    assert_eq!(summary.total_downloads, 7);

    assert!(
        database
            .set_release_yanked(package.id, "1.0.0", true, Some("test"))
            .await?
    );
    let files = database.get_package_files(package.id).await?;
    let file = files.first().ok_or("expected at least one release file")?;
    assert!(file.is_yanked);
    assert_eq!(file.yanked_reason.as_deref(), Some("test"));

    // Un-yanking without a reason must clear the stored reason.
    assert!(
        database
            .set_release_yanked(package.id, "1.0.0", false, None)
            .await?
    );
    let files = database.get_package_files(package.id).await?;
    let file = files.first().ok_or("expected at least one release file")?;
    assert!(!file.is_yanked);
    assert!(file.yanked_reason.is_none());

    assert!(database.delete_release(package.id, "1.0.0").await?);
    assert!(database.get_package_files(package.id).await?.is_empty());
    Ok(())
}

/// A user with a session, an API token and a pending email verification token.
async fn seed_user_with_dependents(
    database: &Database,
    email_local_part: &str,
) -> Result<User, Box<dyn std::error::Error>> {
    let email = EmailAddress::new_unchecked(format!("{email_local_part}@example.com"));
    let user = database
        .create_user(&UserCreate {
            name: UserName::new("Cascade User")?,
            email: email.clone(),
            password: "cascade-password".to_owned(),
            is_admin: false,
        })
        .await?;
    database
        .create_session(
            &user.id,
            &format!("{email_local_part}-session-token"),
            Utc::now() + Duration::hours(1),
            None,
            None,
        )
        .await?;
    database
        .create_token(CreateToken {
            user_id: &user.id,
            name: "cascade token",
            token_prefix: "pypi_tok_dd",
            token_hash: &format!("{email_local_part}-token-digest"),
            scopes: vec!["packages:publish".to_owned()],
            allowed_packages: None,
            expires_at: None,
        })
        .await?;
    database
        .issue_and_enqueue_verification(
            user.id,
            &email,
            Utc::now() + Duration::hours(1),
            &url::Url::parse("https://app.example.com").unwrap(),
            &PayloadCipher::generate(),
        )
        .await?;
    Ok(user)
}

#[tokio::test]
async fn sqlite_users_delete_removes_an_existing_user() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let db = support::sqlite(&temp_dir.path().join("delete.sqlite")).await?;
    let user = seed_user_with_dependents(&db.database, "delete-user").await?;

    assert!(db.database.delete_user(&user.id).await?);
    assert!(!db.database.delete_user(&user.id).await?);
    Ok(())
}

/// The `ON DELETE CASCADE` foreign keys must remove every row that references
/// a deleted user.
async fn assert_user_deletion_cascades_to_dependents(
    db: &TestDb,
) -> Result<(), Box<dyn std::error::Error>> {
    let user = seed_user_with_dependents(&db.database, "cascade-user").await?;
    assert_eq!(db.count_for_user("accounts", user.id).await?, 1);

    assert!(db.database.delete_user(&user.id).await?);

    assert!(
        db.database
            .get_session_by_token("cascade-user-session-token")
            .await?
            .is_none(),
        "sessions must cascade"
    );
    assert!(
        db.database
            .get_token_by_hash("cascade-user-token-digest")
            .await?
            .is_none(),
        "API tokens must cascade"
    );
    for table in ["accounts", "email_verification_tokens"] {
        assert_eq!(
            db.count_for_user(table, user.id).await?,
            0,
            "{table} must cascade"
        );
    }
    Ok(())
}

#[tokio::test]
async fn sqlite_user_deletion_cascades_to_dependents() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let db = support::sqlite(&temp_dir.path().join("cascade.sqlite")).await?;
    assert_user_deletion_cascades_to_dependents(&db).await
}

#[tokio::test]
async fn postgres_user_deletion_cascades_to_dependents() -> Result<(), Box<dyn std::error::Error>> {
    let Some(db) = support::postgres().await? else {
        return Ok(());
    };
    assert_user_deletion_cascades_to_dependents(&db).await
}

#[tokio::test]
async fn sqlite_repository_contract() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let db = support::sqlite(&temp_dir.path().join("contract.sqlite")).await?;
    run_full_contract(&db.database).await
}

#[tokio::test]
async fn postgres_repository_contract() -> Result<(), Box<dyn std::error::Error>> {
    let Some(db) = support::postgres().await? else {
        return Ok(());
    };
    run_full_contract(&db.database).await
}
