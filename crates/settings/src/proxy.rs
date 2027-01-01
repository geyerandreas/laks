use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use url::Url;

static DEFAULT_PROXY_URL: LazyLock<Url> = LazyLock::new(|| {
    Url::parse("https://files.pythonhosted.org/packages/").expect("valid static PyPI files URL")
});

static DEFAULT_INDEX_URL: LazyLock<Url> = LazyLock::new(|| {
    Url::parse("https://pypi.org/simple/").expect("valid static PyPI simple index URL")
});

static DEFAULT_API_URL: LazyLock<Url> =
    LazyLock::new(|| Url::parse("https://pypi.org/pypi/").expect("valid static PyPI JSON API URL"));

/// Returns the default base URL for downloading PyPI distribution files
/// (wheels and source distributions).
///
/// The URL is parsed once on first access and always ends with a trailing slash
/// so relative paths can be appended safely with [`Url::join`].
///
/// Example:
/// ```
/// let proxy_url = default_proxy_url();
/// let file_url = proxy_url.join("source/r/requests/requests-2.32.3.tar.gz").unwrap();
/// assert_eq!(file_url.as_str(), "https://files.pythonhosted.org/packages/source/r/requests/requests-2.32.3.tar.gz");
/// ```
fn default_proxy_url() -> Url {
    DEFAULT_PROXY_URL.clone()
}

/// Returns the default base URL for the PyPI Simple Repository API
/// (PEP 503 HTML and PEP 691 JSON).
///
/// The URL is parsed once on first access and always ends with a trailing slash
/// so normalized project paths can be appended safely with [`Url::join`].
///
/// Example:
/// ```
/// let index_url = default_index_url();
/// let project_url = index_url.join("requests/").unwrap();
/// assert_eq!(project_url.as_str(), "https://pypi.org/simple/requests/");
/// ```
fn default_index_url() -> Url {
    DEFAULT_INDEX_URL.clone()
}

/// Returns the default base URL for the PyPI JSON metadata API.
///
/// The URL is parsed once on first access and always ends with a trailing slash
/// so endpoints such as `<project>/json` can be appended safely with [`Url::join`].
///
/// Example:
/// ```
/// let api_url = default_api_url();
/// let project_json_url = api_url.join("requests/json").unwrap();
/// assert_eq!(project_json_url.as_str(), "https://pypi.org/pypi/requests/json");
/// ```
fn default_api_url() -> Url {
    DEFAULT_API_URL.clone()
}

/// Default user-agent sent with requests to pypi.org. This is the single source
/// of truth for the default user-agent across the whole codebase.
pub const DEFAULT_USER_AGENT: &str = "laks";

fn default_user_agent() -> String {
    DEFAULT_USER_AGENT.to_string()
}

#[derive(Debug, Serialize, Deserialize, Eq, PartialEq, Clone)]
pub struct Proxy {
    pub url: Url,
    pub index: Url,
    pub api: Url,
    pub user_agent: String,
}

impl Default for Proxy {
    fn default() -> Self {
        Self {
            url: default_proxy_url(),
            index: default_index_url(),
            api: default_api_url(),
            user_agent: default_user_agent(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_pypi_urls_are_valid_and_joinable() {
        for url in [default_proxy_url(), default_index_url(), default_api_url()] {
            assert_eq!(url.scheme(), "https");
            assert!(
                url.path().ends_with('/'),
                "base URL must end with '/' so Url::join does not replace the last segment: {url}"
            );
        }

        assert_eq!(
            default_proxy_url()
                .join("source/r/requests/requests-2.32.3.tar.gz")
                .unwrap()
                .as_str(),
            "https://files.pythonhosted.org/packages/source/r/requests/requests-2.32.3.tar.gz"
        );
        assert_eq!(
            default_index_url().join("requests/").unwrap().as_str(),
            "https://pypi.org/simple/requests/"
        );
        assert_eq!(
            default_api_url().join("requests/json").unwrap().as_str(),
            "https://pypi.org/pypi/requests/json"
        );
    }
}
