use crate::settings::BASE_DIRECTORY;
use serde::{Deserialize, Serialize};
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
