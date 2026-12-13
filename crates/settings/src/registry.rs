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
    pub fn with_base_directory(mut self, base_directory: &str) -> Self {
        self.data_directory = format!("{base_directory}/storage");
        self
    }
}
