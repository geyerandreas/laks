//! Migration-focused tests: idempotency/ordering sanity for both the
//! SQLite and PostgreSQL migration sets `laks_db::migrate` runs.
mod support;

use laks_settings::database::DbPool;
use std::fs;

/// `laks_db::migrate` (and `sqlx::migrate!`) must be safe to run again
/// against an already-migrated database (this is exactly what happens on
/// every normal application startup).
#[tokio::test]
async fn sqlite_migrations_are_idempotent() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let path = temp_dir.path().join("idempotent.sqlite");
    let pool = support::sqlite_pool(&path).await?;

    // Running the exact same migration set a second time against the same
    // database must be a no-op, not an error.
    laks_db::migrate(&pool).await?;
    Ok(())
}

/// The applied migration versions recorded by sqlx must exactly match the
/// migration files on disk, in the same order. This guards against a
/// migration file being renamed/renumbered/removed without updating the
/// `_sqlx_migrations` history it would leave behind on any already-deployed
/// database.
#[tokio::test]
async fn applied_migrations_match_files_on_disk_in_order() -> Result<(), Box<dyn std::error::Error>>
{
    let migrations_dir =
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/sqlite"));
    let mut file_versions: Vec<i64> = fs::read_dir(migrations_dir)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file_name = entry.file_name().into_string().ok()?;
            if !file_name.ends_with(".sql") {
                return None;
            }
            file_name.split('_').next()?.parse::<i64>().ok()
        })
        .collect();
    file_versions.sort_unstable();
    assert!(
        !file_versions.is_empty(),
        "expected at least one *.sql migration file in {}",
        migrations_dir.display()
    );

    let temp_dir = tempfile::TempDir::new()?;
    let pool = support::sqlite_pool(&temp_dir.path().join("order.sqlite")).await?;
    let DbPool::Sqlite(raw) = &pool else {
        unreachable!("test pool is always sqlite")
    };
    let mut applied_versions: Vec<i64> = sqlx::query_scalar(
        "SELECT version FROM _sqlx_migrations WHERE success = TRUE ORDER BY version ASC",
    )
    .fetch_all(raw)
    .await?;
    applied_versions.sort_unstable();

    assert_eq!(
        applied_versions, file_versions,
        "the recorded migration history must contain exactly the migration files on disk"
    );

    Ok(())
}

/// Canonical PostgreSQL-portability check: the production PostgreSQL
/// migration set (`migrations/postgres`) must apply cleanly, be idempotent
/// on a second run, and leave behind exactly the migration history recorded
/// on disk — the same guarantees `sqlite_migrations_are_idempotent` and
/// `applied_migrations_match_files_on_disk_in_order` make for SQLite.
#[tokio::test]
async fn postgres_migrations_portability() -> Result<(), Box<dyn std::error::Error>> {
    let Some(pool) = support::postgres_pool().await? else {
        return Ok(());
    };

    // `support::postgres_pool` already ran `laks_db::migrate` once to set up
    // the schema; running it again against the same (now-migrated) schema
    // must be a no-op, not an error.
    laks_db::migrate(&pool).await?;

    let migrations_dir =
        std::path::Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/migrations/postgres"));
    let mut file_versions: Vec<i64> = fs::read_dir(migrations_dir)?
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let file_name = entry.file_name().into_string().ok()?;
            if !file_name.ends_with(".sql") {
                return None;
            }
            file_name.split('_').next()?.parse::<i64>().ok()
        })
        .collect();
    file_versions.sort_unstable();

    let DbPool::Postgres(raw) = &pool else {
        unreachable!("support::postgres_pool always returns a Postgres pool")
    };
    let mut applied_versions: Vec<i64> = sqlx::query_scalar(
        "SELECT version FROM _sqlx_migrations WHERE success = TRUE ORDER BY version ASC",
    )
    .fetch_all(raw)
    .await?;
    applied_versions.sort_unstable();

    assert_eq!(
        applied_versions, file_versions,
        "the recorded migration history must contain exactly the migration files on disk"
    );

    Ok(())
}
