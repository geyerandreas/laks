use crate::settings::BASE_DIRECTORY;
use serde::{Deserialize, Serialize};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqlitePoolOptions},
};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum DatabaseConfig {
    Sqlite(SqliteConfig),
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self::Sqlite(SqliteConfig::default())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SqliteConfig {
    pub path: PathBuf,
}

impl Default for SqliteConfig {
    fn default() -> Self {
        Self::with_base_directory(BASE_DIRECTORY)
    }
}

impl SqliteConfig {
    pub fn with_base_directory(base_directory: impl AsRef<Path>) -> Self {
        let mut path = base_directory.as_ref().to_path_buf();

        if path.is_relative() && !path.starts_with(".") {
            path = Path::new(".").join(path);
        }
        path.push("laks.sqlite");

        Self { path }
    }

    pub fn connection_string(&self) -> String {
        let path_str = self.path.to_string_lossy().replace('\\', "/");
        format!("sqlite://{path_str}?mode=rwc")
    }
}

#[derive(Debug, Clone)]
pub enum DbPool {
    Sqlite(SqlitePool),
}

impl DatabaseConfig {
    pub async fn connect(&self) -> Result<DbPool, sqlx::Error> {
        match self {
            DatabaseConfig::Sqlite(cfg) => {
                let options = SqliteConnectOptions::new()
                    .filename(&cfg.path)
                    .create_if_missing(true)
                    .foreign_keys(true);

                let pool = SqlitePoolOptions::new()
                    .max_connections(5)
                    .connect_with(options)
                    .await?;

                Ok(DbPool::Sqlite(pool))
            }
        }
    }
}
