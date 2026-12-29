use laks_auth::password::{hash_password, verify_password};
use laks_db::{DatabaseProvider, error::DatabaseError};
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum ChangePasswordError {
    #[error("invalid current credentials")]
    InvalidCredentials,
    #[error("new password must be at least 8 characters")]
    InvalidPassword,
    #[error("database error: {0}")]
    Database(#[from] DatabaseError),
    #[error("password hashing error: {0}")]
    PasswordHash(#[from] laks_auth::error::AuthError),
}

/// Verify the current password and atomically replace its hash.
///
/// # Errors
/// Returns an error when the password is invalid, credentials do not match, or persistence fails.
pub async fn change_password(
    database: &dyn DatabaseProvider,
    user_id: &Uuid,
    current_password: &str,
    new_password: &str,
) -> Result<(), ChangePasswordError> {
    if new_password.chars().count() < 8 {
        return Err(ChangePasswordError::InvalidPassword);
    }

    let credentials = database
        .get_auth_credentials_by_id(user_id)
        .await?
        .ok_or(ChangePasswordError::InvalidCredentials)?;

    if !verify_password(current_password, &credentials.password_hash) {
        return Err(ChangePasswordError::InvalidCredentials);
    }

    let password_hash = hash_password(new_password)?;
    let updated = database
        .update_password_and_revoke_sessions(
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
