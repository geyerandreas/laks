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

#[cfg(test)]
mod tests {
    use super::Registry;

    #[test]
    fn default_data_directory_is_rooted_at_the_base_directory_constant() {
        assert_eq!(Registry::default().data_directory, ".laks/storage");
    }

    #[test]
    fn with_base_directory_overrides_the_data_directory() {
        let registry = Registry::default().with_base_directory("/srv/laks");
        assert_eq!(registry.data_directory, "/srv/laks/storage");
    }
}
