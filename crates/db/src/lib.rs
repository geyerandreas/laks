use laks_settings::database::DbPool;

pub mod email_verification;
pub mod error;
pub mod registry;
pub mod tokens;
pub mod users;

pub async fn migrate(pool: &DbPool) -> Result<(), sqlx::migrate::MigrateError> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::migrate!("./migrations/sqlite").run(pool).await,
        DbPool::Postgres(pool) => sqlx::migrate!("./migrations/postgres").run(pool).await,
    }
}
