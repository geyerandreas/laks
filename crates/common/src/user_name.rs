use std::{fmt::Display, ops::Deref};

use serde::{Deserialize, Serialize};
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{
        ObjectBuilder, RefOr, Type,
        schema::{Schema, SchemaType},
    },
};

use crate::bounded_string::{BoundedString, ValidationError};

/// Maximal length of user names in characters.
pub const MAX_NAME_LEN: usize = 64;
/// Minimal length of user names in characters.
pub const MIN_NAME_LEN: usize = 1;

#[derive(Debug, thiserror::Error)]
pub enum UserNameError {
    #[error(transparent)]
    Length(#[from] ValidationError),
    #[error("username cannot contain colons (':')")]
    ContainsColon,
    #[error("username cannot contain control characters")]
    ContainsControlChar,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(transparent)]
pub struct UserName(BoundedString<MIN_NAME_LEN, MAX_NAME_LEN>);

impl UserName {
    /// Creates a user name after validating its length and contents.
    ///
    /// # Errors
    ///
    /// Returns an error if the value is too short or long, contains a colon,
    /// or contains control characters.
    pub fn new(value: impl Into<String>) -> Result<Self, UserNameError> {
        let bounded = BoundedString::<MIN_NAME_LEN, MAX_NAME_LEN>::new(value.into().trim())?;
        if bounded.contains(':') {
            return Err(UserNameError::ContainsColon);
        }

        if bounded.chars().any(char::is_control) {
            return Err(UserNameError::ContainsControlChar);
        }

        Ok(Self(bounded))
    }

    #[must_use]
    pub fn into_inner(self) -> String {
        self.0.into_inner()
    }

    pub fn from_unchecked(value: impl Into<String>) -> Self {
        Self(BoundedString::<MIN_NAME_LEN, MAX_NAME_LEN>::from_unchecked(
            value.into(),
        ))
    }
}

impl PartialSchema for UserName {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(SchemaType::new(Type::String))
            .min_length(Some(MIN_NAME_LEN))
            .max_length(Some(MAX_NAME_LEN))
            .pattern(Some(r"^[^:\p{C}]+$"))
            .examples(["rustacean_99"])
            .into()
    }
}

impl ToSchema for UserName {}

impl From<UserName> for String {
    fn from(name: UserName) -> Self {
        name.0.into_inner()
    }
}

impl TryFrom<String> for UserName {
    type Error = UserNameError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl<'de> Deserialize<'de> for UserName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Self::new(s).map_err(serde::de::Error::custom)
    }
}

impl Deref for UserName {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<str> for UserName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for UserName {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn valid_names_are_accepted() {
        let valid_names = vec![
            "alice",
            "bob",
            "charlie123",
            "user_name_with_underscores",
            "user-name-with-dashes",
            "user.name.with.dots",
        ];
        for name in valid_names {
            assert!(UserName::new(name).is_ok());
        }
    }

    #[test]
    fn empty_and_whitespace_names_are_rejected() {
        let invalid_names = vec!["", " ", "\n", "\t"];
        for name in invalid_names {
            let result = UserName::new(name);
            assert!(result.is_err());
        }
    }

    #[test]
    fn control_characters_are_rejected() {
        let result = UserName::new("ali\nce");
        assert!(matches!(result, Err(UserNameError::ContainsControlChar)));
    }

    #[test]
    fn names_with_colon_are_rejected() {
        assert!(matches!(
            UserName::new("user:name"),
            Err(UserNameError::ContainsColon)
        ));
    }
}
