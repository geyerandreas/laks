use serde::{Deserialize, Serialize};

use crate::{
    database::DatabaseConfig, local::Local, log::Log, oauth2::OAuth2, registry::Registry,
    setup::Setup,
};

pub const BASE_DIRECTORY: &str = ".laks";

#[derive(Debug, Serialize, Deserialize)]
pub struct Settings {
    pub database: DatabaseConfig,
    pub registry: Registry,
    pub log: Log,
    pub oauth2: OAuth2,
    pub local: Local,
    pub setup: Setup,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            database: DatabaseConfig::default(),
            registry: Registry::default(),
            log: Log::default(),
            oauth2: OAuth2::default(),
            local: Local::default(),
            setup: Setup::default(),
        }
    }
}
