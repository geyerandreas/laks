mod support;

use laks_migration::Migrator;
use sea_orm::{ConnectionTrait, Statement};
use sea_orm_migration::MigratorTrait;
use support::TestDb;

/// The recorded history must match the registered migrations, and migrating
/// again (as every application startup does) must be a no-op.
async fn assert_migrations_are_recorded_and_idempotent(
    db: &TestDb,
) -> Result<(), Box<dyn std::error::Error>> {
    db.database.migrate().await?;

    let applied = db
        .raw
        .query_all_raw(Statement::from_string(
            db.raw.get_database_backend(),
            "SELECT version FROM seaql_migrations ORDER BY version",
        ))
        .await?
        .iter()
        .map(|row| row.try_get_by_index::<String>(0))
        .collect::<Result<Vec<_>, _>>()?;
    let registered: Vec<String> = Migrator::migrations()
        .iter()
        .map(|migration| migration.name().to_owned())
        .collect();
    assert!(!registered.is_empty());
    assert_eq!(applied, registered);
    Ok(())
}

#[tokio::test]
async fn sqlite_migrations_are_recorded_and_idempotent() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let db = support::sqlite(&temp_dir.path().join("migrations.sqlite")).await?;
    assert_migrations_are_recorded_and_idempotent(&db).await
}

#[tokio::test]
async fn postgres_migrations_are_recorded_and_idempotent() -> Result<(), Box<dyn std::error::Error>>
{
    let Some(db) = support::postgres().await? else {
        return Ok(());
    };
    assert_migrations_are_recorded_and_idempotent(&db).await
}
