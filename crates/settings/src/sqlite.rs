use crate::settings::BASE_DIRECTORY;
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Serialize, Deserialize)]
pub struct SQLite {
    pub address: String,
    pub port: u16,
    pub db: String,
    pub user: String,
    pub password: String,
}

impl Default for SQLite {
    fn default() -> Self {
        Self {
            address: "localhost".to_string(),
            port: 0,
            db: format!("sqlite://./{BASE_DIRECTORY}/laks.sqlite?mode=rwc"),
            user: String::new(),
            password: String::new(),
        }
    }
}

impl SQLite {
    pub fn with_base_directory(mut self, base_directory: impl AsRef<Path>) -> Self {
        let database_path = Path::new(base_directory.as_ref()).join("laks.sqlite");
        let database_path = if database_path.is_absolute() {
            database_path.display().to_string()
        } else {
            format!("./{}", database_path.display())
        };
        self.db = format!("sqlite://{database_path}?mode=rwc");
        self
    }
}
