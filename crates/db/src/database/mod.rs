//! The `SeaORM` implementation of [`DatabaseProvider`] for SQLite and PostgreSQL.

mod email_verification;
mod outbox;
mod registry;
mod tokens;
mod users;
use laks_migration::Migrator;
use laks_settings::database::DatabaseConfig;
use sea_orm::{
    ConnectOptions, DatabaseConnection, DatabaseTransaction, DbBackend, SqliteTransactionMode,
    TransactionOptions, TransactionTrait,
};
use sea_orm_migration::migrator::MigratorTrait;

use crate::{DatabaseProvider, error::Result};

const MAX_CONNECTIONS: u32 = 5;

#[derive(Debug, Clone)]
pub struct Database {
    db: DatabaseConnection,
}

impl Database {
    /// Connect to the configured database and apply pending migrations.
    ///
    /// # Errors
    /// Returns an error if the connection or a migration fails.
    pub async fn connect(config: &DatabaseConfig) -> Result<Self> {
        Self::open_and_migrate(connect_options(config)).await
    }

    /// Like [`Self::connect`], for a `sqlite:` or `postgres://` URL.
    ///
    /// # Errors
    /// Returns an error if the connection or a migration fails.
    pub async fn connect_url(url: &str) -> Result<Self> {
        let mut options = ConnectOptions::new(url);
        // Every connection to an in-memory database would see its own copy.
        options.max_connections(if url.contains(":memory:") {
            1
        } else {
            MAX_CONNECTIONS
        });
        Self::open_and_migrate(options).await
    }

    /// Check that the configured database is reachable, without migrating it.
    ///
    /// # Errors
    /// Returns an error if the connection fails.
    pub async fn test_connection(config: &DatabaseConfig) -> Result<()> {
        let database = Self::open(connect_options(config)).await?;
        database.db.ping().await?;
        database.db.close().await?;
        Ok(())
    }

    /// Apply pending migrations.
    ///
    /// # Errors
    /// Returns an error if a migration fails.
    pub async fn migrate(&self) -> Result<()> {
        Migrator::up(&self.db, None).await?;
        Ok(())
    }

    async fn open(mut options: ConnectOptions) -> Result<Self> {
        options.sqlx_logging_level(log::LevelFilter::Debug);
        Ok(Self {
            db: sea_orm::Database::connect(options).await?,
        })
    }

    async fn open_and_migrate(options: ConnectOptions) -> Result<Self> {
        let database = Self::open(options).await?;
        database.migrate().await?;
        Ok(database)
    }

    fn is_sqlite(&self) -> bool {
        self.db.get_database_backend() == DbBackend::Sqlite
    }

    /// Begin a transaction that reads before it writes. SQLite fails such a
    /// transaction with `database is locked`, without waiting, when another
    /// writer gets in between; taking the write lock up front avoids that.
    async fn begin_write(&self) -> Result<DatabaseTransaction> {
        Ok(self
            .db
            .begin_with_options(TransactionOptions {
                sqlite_transaction_mode: Some(SqliteTransactionMode::Immediate),
                ..Default::default()
            })
            .await?)
    }
}

impl DatabaseProvider for Database {}

/// Connection settings are applied to the driver options, so that paths and
/// passwords never need URL escaping.
fn connect_options(config: &DatabaseConfig) -> ConnectOptions {
    let mut options;
    match config {
        DatabaseConfig::Sqlite(config) => {
            let path = config.path.clone();
            // The URL only selects the driver; the path is set below.
            options = ConnectOptions::new("sqlite://laks.sqlite");
            options.map_sqlx_sqlite_opts(move |driver| {
                driver
                    .filename(&path)
                    .create_if_missing(true)
                    .foreign_keys(true)
            });
        }
        DatabaseConfig::Postgres(config) => {
            let config = config.clone();
            options = ConnectOptions::new(format!(
                "postgres://localhost/?sslmode={}",
                config.sslmode.as_str()
            ));
            options.map_sqlx_postgres_opts(move |driver| {
                let driver = driver
                    .host(&config.host)
                    .port(config.port)
                    .database(&config.database)
                    .username(&config.user);
                match &config.password {
                    Some(password) => driver.password(password),
                    None => driver,
                }
            });
        }
    }
    options.max_connections(MAX_CONNECTIONS);
    options
}
