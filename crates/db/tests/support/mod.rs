//! Shared, backend-agnostic test support for the `laks-db` contract suite.
//!
//! The *same* assertions run against SQLite (always available) and PostgreSQL
//! (opt-in, via `TEST_DATABASE_URL`), so both backends are held to the same bar.

// Every test binary compiles this module but only uses part of it.
#![allow(dead_code)]

use std::path::Path;

use laks_db::Database;
use sea_orm::{ConnectionTrait, DatabaseConnection, DbErr, Statement, Value};
use uuid::Uuid;

/// Environment variable consulted for an opt-in PostgreSQL backend under test.
pub const TEST_DATABASE_URL_VAR: &str = "TEST_DATABASE_URL";

/// A migrated database plus a raw connection to it, for what the storage API
/// does not expose.
pub struct TestDb {
    pub database: Database,
    pub raw: DatabaseConnection,
}

impl TestDb {
    async fn connect(url: &str) -> Result<Self, Box<dyn std::error::Error>> {
        Ok(Self {
            database: Database::connect_url(url).await?,
            raw: sea_orm::Database::connect(url).await?,
        })
    }

    fn statement(&self, sql: &str, values: Vec<Value>) -> Statement {
        Statement::from_sql_and_values(self.raw.get_database_backend(), sql, values)
    }

    pub async fn execute(&self, sql: &str, values: Vec<Value>) -> Result<(), DbErr> {
        self.raw.execute_raw(self.statement(sql, values)).await?;
        Ok(())
    }

    /// Run a query returning one row with one column.
    pub async fn scalar<T: sea_orm::TryGetable>(
        &self,
        sql: &str,
        values: Vec<Value>,
    ) -> Result<T, DbErr> {
        self.raw
            .query_one_raw(self.statement(sql, values))
            .await?
            .ok_or_else(|| DbErr::RecordNotFound(sql.to_owned()))?
            .try_get_by_index(0)
    }

    pub async fn count_for_user(&self, table: &str, user_id: Uuid) -> Result<i64, DbErr> {
        self.scalar(
            &format!("SELECT COUNT(*) FROM {table} WHERE user_id = $1"),
            vec![user_id.into()],
        )
        .await
    }
}

/// A fresh, file-backed SQLite database at `path`.
pub async fn sqlite(path: &Path) -> Result<TestDb, Box<dyn std::error::Error>> {
    TestDb::connect(&format!("sqlite://{}?mode=rwc", path.display())).await
}

/// A fresh schema in the PostgreSQL instance referenced by `TEST_DATABASE_URL`.
///
/// Each call uses its own randomly named schema, so tests never see each
/// other's rows. Schemas are not dropped: use a throwaway instance.
///
/// Returns `Ok(None)`, after printing setup guidance, when the variable is unset.
pub async fn postgres() -> Result<Option<TestDb>, Box<dyn std::error::Error>> {
    let Ok(url) = std::env::var(TEST_DATABASE_URL_VAR) else {
        eprintln!(
            "\nskipping PostgreSQL test: {TEST_DATABASE_URL_VAR} is not set\n\
             To run it:\n\
             \u{20}    docker run --rm -d --name laks-test-postgres \\\n\
             \u{20}      -e POSTGRES_PASSWORD=laks -e POSTGRES_DB=laks_test -p 5432:5432 postgres:17\n\
             \u{20}    export {TEST_DATABASE_URL_VAR}=postgres://postgres:laks@localhost:5432/laks_test\n\
             \u{20}    cargo test -p laks-db -- --nocapture\n"
        );
        return Ok(None);
    };

    let schema = format!("laks_test_{}", Uuid::now_v7().simple());
    let admin = sea_orm::Database::connect(&url).await?;
    admin
        .execute_unprepared(&format!("CREATE SCHEMA \"{schema}\""))
        .await?;
    admin.close().await?;

    let separator = if url.contains('?') { '&' } else { '?' };
    let url = format!("{url}{separator}options[search_path]={schema}");
    Ok(Some(TestDb::connect(&url).await?))
}
