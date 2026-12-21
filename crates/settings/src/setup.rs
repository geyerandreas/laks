use laks_common::{email_address::EmailAddress, user_name::UserName};
use serde::{Deserialize, Serialize};

pub const SETUP_USER_NAME: &str = "admin";
pub const SETUP_PASSWORD: &str = "password";
pub const SETUP_EMAIL: &str = "admin@example.com";

#[derive(Debug, Serialize, Deserialize)]
pub struct Setup {
    pub admin_name: UserName,
    pub admin_password: String,
    pub admin_email: EmailAddress,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            admin_name: UserName::from_unchecked(SETUP_USER_NAME.to_owned()),
            admin_password: std::env::var("LAKS_ADMIN_PASSWORD")
                .unwrap_or(SETUP_PASSWORD.to_owned()),
            admin_email: EmailAddress::new_unchecked(SETUP_EMAIL.to_owned()),
        }
    }
}
