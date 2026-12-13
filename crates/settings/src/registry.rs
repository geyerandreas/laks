use std::path::Path;

use crate::settings::BASE_DIRECTORY;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Registry {
    pub data_directory: String,
}

impl Default for Registry {
    fn default() -> Self {
        Self {
            data_directory: format!("{BASE_DIRECTORY}/storage"),
        }
    }
}

impl Registry {
    pub fn with_base_directory(mut self, base_directory: impl AsRef<Path>) -> Self {
        self.data_directory = format!("{}/storage", base_directory.as_ref().display());
        self
    }
}
