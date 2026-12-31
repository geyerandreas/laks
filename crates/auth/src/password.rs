use crate::error::Result;
use argon2::{Argon2, PasswordVerifier};
use argon2::{PasswordHash, PasswordHasher};

/// Hashes a password using Argon2.
///
/// # Errors
///
/// Returns an error if password hashing fails.
pub fn hash_password(password: &str) -> Result<String> {
    let result = Argon2::default().hash_password(password.as_bytes())?;
    Ok(result.to_string())
}

#[must_use]
pub fn verify_password(password: &str, encoded_hash: &str) -> bool {
    let Ok(parsed_hash) = PasswordHash::new(encoded_hash) else {
        return false;
    };

    Argon2::default()
        .verify_password(password.as_bytes(), &parsed_hash)
        .is_ok()
}
