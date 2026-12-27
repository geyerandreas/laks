use laks_common::{email_address::EmailAddress, user_name::UserName};
use serde::{Deserialize, Serialize};

pub const SETUP_USER_NAME: &str = "admin";
pub const SETUP_PASSWORD: &str = "password";
pub const SETUP_EMAIL: &str = "admin@example.com";

#[derive(Serialize, Deserialize)]
pub struct Setup {
    pub admin_name: UserName,
    #[serde(default = "default_admin_password", skip_serializing)]
    pub admin_password: String,
    pub admin_email: EmailAddress,
}

fn default_admin_password() -> String {
    std::env::var("LAKS_ADMIN_PASSWORD").unwrap_or_else(|_| SETUP_PASSWORD.to_owned())
}

impl std::fmt::Debug for Setup {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Setup")
            .field("admin_name", &self.admin_name)
            .field("admin_password", &"<redacted>")
            .field("admin_email", &self.admin_email)
            .finish()
    }
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            admin_name: UserName::from_unchecked(SETUP_USER_NAME.to_owned()),
            admin_password: default_admin_password(),
            admin_email: EmailAddress::new_unchecked(SETUP_EMAIL.to_owned()),
        }
    }
}
