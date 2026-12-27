//! Shared, backend-agnostic test support for the `laks-db` contract suite.
//!
//! The goal of this module is to let the *same* contract assertions run
//! against both a SQLite-backed `DbPool` (always available) and a
//! PostgreSQL pool (opt-in, via `TEST_DATABASE_URL`), so the two backends are
//! held to literally the same bar. See `repository_contract.rs` and
//! `migrations.rs` for how both are exercised.

use laks_settings::database::{DatabaseConfig, DbPool, SqliteConfig};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use std::{path::Path, str::FromStr};

/// Environment variable consulted for an opt-in PostgreSQL backend under test.
pub const TEST_DATABASE_URL_VAR: &str = "TEST_DATABASE_URL";

/// Connects to (and migrates) a fresh, file-backed SQLite database at `path`.
///
/// Uses `DatabaseConfig::connect`, the same entry point production uses, so
/// pragmas such as `foreign_keys = ON` are applied identically to a real
/// deployment instead of relying on an ad-hoc connection string.
///
/// # Errors
/// Returns an error if the connection or migration fails.
pub async fn sqlite_pool(path: &Path) -> Result<DbPool, Box<dyn std::error::Error>> {
    let pool = DatabaseConfig::Sqlite(SqliteConfig {
        path: path.to_path_buf(),
    })
    .connect()
    .await?;
    laks_db::migrate(&pool).await?;
    Ok(pool)
}

/// Prints exact, copy-pasteable setup guidance for the PostgreSQL contract
/// tests to stderr (visible with `cargo test -- --nocapture`).
pub fn print_postgres_skip_guidance(reason: &str) {
    eprintln!(
        "\nskipping PostgreSQL contract test: {reason}\n\
         To run it:\n\
         \n\
         1) Start a throwaway PostgreSQL instance, e.g.:\n\
         \u{20}    docker run --rm -d --name laks-test-postgres \\\n\
         \u{20}      -e POSTGRES_PASSWORD=laks -e POSTGRES_DB=laks_test -p 5432:5432 postgres:17\n\
         \n\
         2) Export the connection string before running the tests:\n\
         \u{20}    export TEST_DATABASE_URL=postgres://postgres:laks@localhost:5432/laks_test\n\
         \n\
         3) Re-run, e.g.:\n\
         \u{20}    cargo test -p laks-db --test repository_contract -- --nocapture\n\
         \u{20}    cargo test -p laks-db --test migrations -- --nocapture\n"
    );
}

/// Connects to the PostgreSQL instance referenced by `TEST_DATABASE_URL`,
/// migrated and ready to use as a `DbPool::Postgres`.
///
/// Every call creates and switches into a fresh, randomly-named schema (via
/// the connection's `search_path`) so concurrently-running tests — and
/// repeated runs against a long-lived (not just throwaway, per-container)
/// PostgreSQL instance — never see each other's rows or collide on unique
/// constraints. Schemas are intentionally not dropped afterwards: the
/// documented setup is a throwaway, `--rm` docker container recreated for
/// each test session, so leftover schemas do not accumulate in practice.
///
/// Returns `Ok(None)` (after printing setup guidance) when the variable is
/// unset, so callers can skip gracefully instead of failing the whole suite
/// when no PostgreSQL instance is available.
///
/// # Errors
/// Returns an error if the variable is set but the connection, schema
/// creation, or migration fails.
pub async fn postgres_pool() -> Result<Option<DbPool>, Box<dyn std::error::Error>> {
    let Ok(database_url) = std::env::var(TEST_DATABASE_URL_VAR) else {
        print_postgres_skip_guidance("TEST_DATABASE_URL is not set");
        return Ok(None);
    };

    let base_options = PgConnectOptions::from_str(&database_url)?;
    let schema = format!("laks_test_{}", uuid::Uuid::now_v7().simple());

    // A short-lived connection using the default search_path to create the
    // isolated schema every subsequent connection on the real pool will use.
    let admin_pool = PgPoolOptions::new()
        .max_connections(1)
        .connect_with(base_options.clone())
        .await?;
    // `schema` is generated from a UUID we create above, never from
    // external input, so this dynamic SQL string is not an injection risk.
    sqlx::query(sqlx::AssertSqlSafe(format!("CREATE SCHEMA \"{schema}\"")))
        .execute(&admin_pool)
        .await?;
    admin_pool.close().await;

    let options = base_options.options([("search_path", schema.as_str())]);
    let pool = PgPoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await?;
    let pool = DbPool::Postgres(pool);
    laks_db::migrate(&pool).await?;
    Ok(Some(pool))
}
