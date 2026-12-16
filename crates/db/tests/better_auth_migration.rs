use sqlx::sqlite::SqlitePoolOptions;

#[tokio::test]
async fn migrates_existing_users_credentials_and_api_tokens() {
    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect("sqlite::memory:")
        .await
        .expect("create in-memory database");
    sqlx::query("PRAGMA foreign_keys = ON")
        .execute(&pool)
        .await
        .expect("enable foreign keys");

    for statement in [
        "CREATE TABLE users (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            name TEXT NOT NULL,
            email TEXT NOT NULL UNIQUE,
            password_hash TEXT NOT NULL DEFAULT '',
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            is_admin BOOLEAN NOT NULL DEFAULT 0,
            auth_version INTEGER NOT NULL DEFAULT 0
        )",
        "CREATE TABLE RevokedTokens (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            token_jti TEXT NOT NULL UNIQUE,
            user_id INTEGER NOT NULL,
            revoked_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (user_id) REFERENCES users(id)
        )",
        "CREATE TABLE ApiTokens (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            user_id INTEGER NOT NULL,
            token_hash TEXT NOT NULL UNIQUE,
            name TEXT NOT NULL,
            created_at DATETIME DEFAULT CURRENT_TIMESTAMP,
            FOREIGN KEY (user_id) REFERENCES users(id) ON DELETE CASCADE
        )",
        "INSERT INTO users (id, name, email, password_hash, is_admin)
         VALUES (42, 'Legacy User', 'legacy@example.com', 'argon2-hash', 1)",
        "INSERT INTO ApiTokens (user_id, token_hash, name)
         VALUES (42, 'token-hash', 'legacy-token')",
    ] {
        sqlx::query(statement)
            .execute(&pool)
            .await
            .expect("prepare legacy schema and data");
    }

    sqlx::raw_sql(include_str!(
        "../migrations/20261216130000_better_auth_schema.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply Better Auth schema migration");

    sqlx::raw_sql(include_str!(
        "../migrations/20261216135400_pluralize_identity_tables.sql"
    ))
    .execute(&pool)
    .await
    .expect("apply plural identity table migration");

    let migrated_user: (String, String, String, bool) =
        sqlx::query_as("SELECT id, name, email, is_admin FROM users WHERE id = '42'")
            .fetch_one(&pool)
            .await
            .expect("read migrated user");
    assert_eq!(
        migrated_user,
        (
            "42".to_owned(),
            "Legacy User".to_owned(),
            "legacy@example.com".to_owned(),
            true
        )
    );

    let credential: (String, String, String, String) = sqlx::query_as(
        "SELECT user_id, account_id, provider_id, password
         FROM accounts WHERE user_id = '42'",
    )
    .fetch_one(&pool)
    .await
    .expect("read migrated credential");
    assert_eq!(
        credential,
        (
            "42".to_owned(),
            "42".to_owned(),
            "credential".to_owned(),
            "argon2-hash".to_owned()
        )
    );

    let api_token: (String, String) = sqlx::query_as("SELECT user_id, token_hash FROM api_tokens")
        .fetch_one(&pool)
        .await
        .expect("read migrated API token");
    assert_eq!(api_token, ("42".to_owned(), "token-hash".to_owned()));

    let active_sessions: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM sessions")
        .fetch_one(&pool)
        .await
        .expect("count migrated sessions");
    assert_eq!(active_sessions, 0);

    let violations = sqlx::query("PRAGMA foreign_key_check")
        .fetch_all(&pool)
        .await
        .expect("check foreign keys");
    assert!(violations.is_empty());

    sqlx::query("DELETE FROM users WHERE id = '42'")
        .execute(&pool)
        .await
        .expect("delete migrated user");
    let remaining_accounts: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM accounts")
        .fetch_one(&pool)
        .await
        .expect("count cascaded accounts");
    let remaining_api_tokens: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM api_tokens")
        .fetch_one(&pool)
        .await
        .expect("count cascaded API tokens");
    assert_eq!(remaining_accounts, 0);
    assert_eq!(remaining_api_tokens, 0);
}
