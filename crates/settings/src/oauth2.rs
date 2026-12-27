use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct OAuth2 {
    /// Enable or disable GitHub `OAuth2` authentication.
    pub enabled: bool,

    /// The GitHub OAuth App client ID.
    pub client_id: Option<String>,

    /// The GitHub OAuth App client secret.
    #[serde(skip_serializing)]
    pub client_secret: Option<String>,

    /// The callback URL registered with the GitHub OAuth App.
    pub redirect_uri: Option<String>,

    /// The scopes requested from GitHub.
    pub scopes: Vec<String>,
}

impl std::fmt::Debug for OAuth2 {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("OAuth2")
            .field("enabled", &self.enabled)
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .field("redirect_uri", &self.redirect_uri)
            .field("scopes", &self.scopes)
            .finish()
    }
}

impl Default for OAuth2 {
    fn default() -> Self {
        Self {
            enabled: false,
            client_id: None,
            client_secret: None,
            redirect_uri: None,
            scopes: default_scopes(),
        }
    }
}

fn default_scopes() -> Vec<String> {
    vec!["read:user".to_owned(), "user:email".to_owned()]
}

impl OAuth2 {
    /// Validates the `OAuth2` configuration.
    ///
    /// # Errors
    /// Returns an error if enabled `OAuth2` settings are incomplete or insecure.
    #[must_use = "configuration validation errors must be handled"]
    pub fn validate(&self) -> Result<(), String> {
        if !self.enabled {
            return Ok(());
        }

        if self
            .client_id
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err("GitHub client ID is required when OAuth2 is enabled".to_string());
        }

        if self
            .client_secret
            .as_deref()
            .is_none_or(|value| value.trim().is_empty())
        {
            return Err("GitHub client secret is required when OAuth2 is enabled".to_string());
        }

        let redirect_uri = self
            .redirect_uri
            .as_deref()
            .ok_or_else(|| "Redirect URI is required when OAuth2 is enabled".to_owned())?;
        let redirect_uri = url::Url::parse(redirect_uri)
            .map_err(|_| "Redirect URI must be an absolute URL".to_owned())?;
        let local_http = redirect_uri.scheme() == "http"
            && redirect_uri
                .host_str()
                .is_some_and(|host| matches!(host, "localhost" | "127.0.0.1" | "::1"));
        if redirect_uri.scheme() != "https" && !local_http {
            return Err("Redirect URI must use HTTPS except for localhost".to_owned());
        }

        if !self.scopes.iter().any(|scope| scope == "read:user")
            || !self.scopes.iter().any(|scope| scope == "user:email")
        {
            return Err("GitHub OAuth2 requires the read:user and user:email scopes".to_owned());
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_default_settings_are_valid() {
        let settings = OAuth2::default();
        assert!(settings.validate().is_ok());
    }

    #[test]
    fn enabled_settings_require_a_secure_redirect_uri() {
        let mut settings = OAuth2 {
            enabled: true,
            client_id: Some("client".to_owned()),
            client_secret: Some("secret".to_owned()),
            redirect_uri: Some("http://example.com/callback".to_owned()),
            ..OAuth2::default()
        };
        assert!(settings.validate().is_err());

        settings.redirect_uri = Some("http://localhost/callback".to_owned());
        assert!(settings.validate().is_ok());
    }
}
