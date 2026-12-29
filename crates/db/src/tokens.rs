use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Debug)]
pub struct ApiToken {
    pub id: Uuid,
    pub user_id: Uuid,
    pub org_id: Option<String>,
    pub name: String,
    pub token_prefix: String,
    pub token_hash: String,
    pub scopes: Vec<String>,
    pub allowed_packages: Option<Vec<String>>,
    pub expires_at: Option<DateTime<Utc>>,
    pub last_used_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
}

pub struct CreateToken<'a> {
    pub user_id: &'a Uuid,
    pub name: &'a str,
    pub token_prefix: &'a str,
    pub token_hash: &'a str,
    pub scopes: Vec<String>,
    pub allowed_packages: Option<Vec<String>>,
    pub expires_at: Option<DateTime<Utc>>,
}
