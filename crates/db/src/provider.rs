//! The storage operations the application depends on.

use chrono::{DateTime, Utc};
use laks_common::{Version, email_address::EmailAddress, user_name::UserName};
use laks_domain::NormalizedName;
use laks_email::outbox::{EmailOutboxStore, PayloadCipher};
use url::Url;
use uuid::Uuid;

use crate::{
    email_verification::EmailVerificationToken,
    error::{ProjectDatabaseError, Result},
    registry::{
        NewRelease, NewReleaseFile, Package, PackageFile, PackageSummary, RegistryFile, Release,
    },
    tokens::{ApiToken, CreateToken},
    users::{AuthCredentials, OAuthUser, Session, User, UserCreate, UserUpdate},
};

/// Users, credentials and sessions.
#[async_trait::async_trait]
pub trait UserStore: Send + Sync {
    async fn get_user(&self, id: &Uuid) -> Result<User>;

    async fn get_user_by_email(&self, email: &EmailAddress) -> Result<Option<User>>;

    /// List all users.
    async fn get_all_users(&self) -> Result<Vec<User>>;

    /// Insert a user and their credential account atomically.
    async fn create_user(&self, user: &UserCreate) -> Result<User>;

    /// Update mutable profile fields. A changed email is unverified again.
    async fn update_user(&self, id: &Uuid, user: &UserUpdate) -> Result<User>;

    /// Delete a user. Related sessions, accounts, and API tokens cascade.
    async fn delete_user(&self, id: &Uuid) -> Result<bool>;

    async fn no_user_exists(&self) -> Result<bool>;

    /// Fetch local password credentials by email.
    async fn get_auth_credentials_by_email(
        &self,
        email: &EmailAddress,
    ) -> Result<Option<AuthCredentials>>;

    /// Fetch local password credentials for a user.
    async fn get_auth_credentials(&self, id: &Uuid) -> Result<Option<AuthCredentials>>;

    /// Find or create a GitHub-backed user without linking by email.
    async fn get_or_create_oauth_user(
        &self,
        provider_id: &str,
        provider_account_id: &str,
        email: &EmailAddress,
        name: &UserName,
    ) -> Result<OAuthUser>;

    async fn create_session(
        &self,
        user_id: &Uuid,
        token: &str,
        expires_at: DateTime<Utc>,
        ip_address: Option<&str>,
        user_agent: Option<&str>,
    ) -> Result<Session>;

    /// Fetch a non-expired session by its bearer token.
    async fn get_session_by_token(&self, token: &str) -> Result<Option<Session>>;

    async fn delete_session(&self, id: &Uuid) -> Result<bool>;

    /// Replace a password and revoke every session in one transaction.
    ///
    /// Returns `false` if `current_password_hash` is no longer current.
    async fn update_password_and_revoke_sessions(
        &self,
        user_id: &Uuid,
        account_id: &Uuid,
        current_password_hash: &str,
        password_hash: &str,
    ) -> Result<bool>;
}

/// API tokens.
#[async_trait::async_trait]
pub trait TokenStore: Send + Sync {
    async fn create_token(&self, request: CreateToken<'_>) -> Result<ApiToken>;

    async fn list_tokens_by_user(&self, user_id: &Uuid) -> Result<Vec<ApiToken>>;

    /// Find an unexpired token by its digest.
    async fn get_token_by_hash(&self, token_hash: &str) -> Result<Option<ApiToken>>;

    async fn touch_token(&self, id: &Uuid, last_used_at: DateTime<Utc>) -> Result<()>;

    /// Delete a token only if it belongs to the given user.
    async fn delete_token_by_user(&self, id: &Uuid, user_id: &Uuid) -> Result<bool>;
}

/// Email address verification.
#[async_trait::async_trait]
pub trait EmailVerificationStore: Send + Sync {
    /// Invalidate unused tokens of the user and issue a new one.
    async fn issue_verification_token(
        &self,
        user_id: Uuid,
        email: &EmailAddress,
        expires_at: DateTime<Utc>,
    ) -> Result<(String, EmailVerificationToken)>;

    /// Like [`Self::issue_verification_token`], and queue the email atomically.
    async fn issue_and_enqueue_verification(
        &self,
        user_id: Uuid,
        email: &EmailAddress,
        expires_at: DateTime<Utc>,
        frontend_base_url: &Url,
        cipher: &PayloadCipher,
    ) -> Result<(String, EmailVerificationToken)>;

    /// Consume a token and mark the matching email verified.
    async fn verify_email_token(&self, raw_token: &str) -> Result<bool>;
}

/// Packages, releases and files.
#[async_trait::async_trait]
pub trait RegistryStore: Send + Sync {
    async fn get_package(
        &self,
        package_name: &NormalizedName,
    ) -> Result<Package, ProjectDatabaseError>;

    async fn get_package_files(
        &self,
        package_id: i32,
    ) -> Result<Vec<RegistryFile>, ProjectDatabaseError>;

    async fn get_packages(&self) -> Result<Vec<String>, ProjectDatabaseError>;

    async fn get_package_summaries(&self) -> Result<Vec<PackageSummary>, ProjectDatabaseError>;

    async fn add_package(&self, package_name: &str) -> Result<Package, ProjectDatabaseError>;

    async fn add_release(&self, release: NewRelease<'_>) -> Result<Release, ProjectDatabaseError>;

    async fn add_release_file(
        &self,
        file: NewReleaseFile<'_>,
    ) -> Result<PackageFile, ProjectDatabaseError>;

    async fn add_package_file(
        &self,
        package_id: i32,
        filename: &str,
        version: &Version,
        requires_python: Option<&str>,
        sha256_hash: &str,
        file_path: &str,
    ) -> Result<PackageFile, ProjectDatabaseError>;

    async fn set_release_yanked(
        &self,
        package_id: i32,
        version: &str,
        yanked: bool,
        reason: Option<&str>,
    ) -> Result<bool, ProjectDatabaseError>;

    async fn delete_release(
        &self,
        package_id: i32,
        version: &str,
    ) -> Result<bool, ProjectDatabaseError>;

    /// Record today's downloads of a file, keeping an existing count.
    async fn add_file_downloads(
        &self,
        file_id: i32,
        download_count: i64,
    ) -> Result<(), ProjectDatabaseError>;
}

/// Everything the application needs from its database.
pub trait DatabaseProvider:
    UserStore + TokenStore + EmailVerificationStore + RegistryStore + EmailOutboxStore
{
}
