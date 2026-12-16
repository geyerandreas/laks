use laks_auth::password::{hash_password, verify_password};
use laks_settings::database::DbPool;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum ChangePasswordError {
    #[error("invalid current credentials")]
    InvalidCredentials,
    #[error("new password must be at least 8 characters")]
    InvalidPassword,
    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),
    #[error("password hashing error: {0}")]
    PasswordHash(#[from] laks_auth::error::AuthError),
}

/// Verify the current password and atomically replace its hash.
///
/// # Errors
/// Returns an error when the password is invalid, credentials do not match, or persistence fails.
pub async fn change_password(
    pool: &DbPool,
    user_id: &Uuid,
    current_password: &str,
    new_password: &str,
) -> Result<(), ChangePasswordError> {
    if new_password.chars().count() < 8 {
        return Err(ChangePasswordError::InvalidPassword);
    }

    let credentials = laks_db::users::get_auth_credentials_by_id(pool, user_id)
        .await?
        .ok_or(ChangePasswordError::InvalidCredentials)?;

    if !verify_password(current_password, &credentials.password_hash) {
        return Err(ChangePasswordError::InvalidCredentials);
    }

    let password_hash = hash_password(new_password)?;
    let updated = laks_db::users::update_password_and_revoke_sessions(
        pool,
        user_id,
        &credentials.account_id,
        &credentials.password_hash,
        &password_hash,
    )
    .await?;

    if !updated {
        return Err(ChangePasswordError::InvalidCredentials);
    }

    Ok(())
}
