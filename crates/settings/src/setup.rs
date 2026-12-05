use laks_common::{email_address::EmailAddress, user_name::UserName};
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub struct Setup {
    pub admin_name: UserName,
    pub admin_password: String,
    pub admin_email: EmailAddress,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            admin_name: UserName::from_unchecked("admin".to_owned()),
            admin_password: std::env::var("LAKS_ADMIN_PASSWORD").unwrap_or("password".to_owned()),
            admin_email: EmailAddress::new_unchecked("admin@example.com".to_owned()),
        }
    }
}
