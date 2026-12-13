use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{
    local::Local, log::Log, oauth2::OAuth2, registry::Registry, setup::Setup, sqlite::SQLite,
};

pub const BASE_DIRECTORY: &str = ".laks";

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub database: SQLite,
    pub registry: Registry,
    pub log: Log,
    pub oauth2: OAuth2,
    pub local: Local,
    pub setup: Setup,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            database: SQLite::default(),
            registry: Registry::default(),
            log: Log::default(),
            oauth2: OAuth2::default(),
            local: Local::default(),
            setup: Setup::default(),
        }
    }
}

impl Settings {
    pub fn with_port(mut self, port: u16) -> Self {
        self.local = self.local.with_port(port);
        self
    }

    pub fn with_base_directory(mut self, base_directory: impl AsRef<Path>) -> Self {
        self.database = self.database.with_base_directory(&base_directory);
        self.registry = self.registry.with_base_directory(&base_directory);
        self
    }
}
