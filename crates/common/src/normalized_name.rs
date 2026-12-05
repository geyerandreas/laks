use std::{fmt, ops::Deref};

use serde::{Deserialize, Serialize};
use thiserror::Error;
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{ObjectBuilder, Type, schema::SchemaType},
};
use zod_rs::prelude::{Schema, string};

#[derive(Debug, Error, PartialEq, Eq)]
pub enum NormalizedNameError {
    #[error(
        "name must start and end with an ASCII letter or digit and contain only ASCII letters, digits, '.', '_' or '-'"
    )]
    InvalidFormat,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, sqlx::Type)]
#[serde(try_from = "String")]
#[sqlx(transparent)]
pub struct NormalizedName(String);

impl NormalizedName {
    pub fn new(name: impl AsRef<str>) -> Result<Self, NormalizedNameError> {
        let name = name.as_ref();
        let schema = string().regex(r"\A[A-Za-z0-9](?:[A-Za-z0-9._-]*[A-Za-z0-9])?\z");
        if schema
            .safe_parse(&serde_json::Value::String(name.to_owned()))
            .is_err()
        {
            return Err(NormalizedNameError::InvalidFormat);
        }

        Ok(Self(normalize(name)))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn into_inner(self) -> String {
        self.0
    }

    /// Takes a normalized name without checks, for names from trusted storage.
    pub fn from_unchecked(name: impl AsRef<str>) -> Self {
        Self(name.as_ref().to_owned())
    }
}

fn normalize(name: &str) -> String {
    let mut normalized = String::with_capacity(name.len());
    let mut previous_was_separator = false;

    for character in name.chars() {
        if matches!(character, '.' | '_' | '-') {
            if !previous_was_separator {
                normalized.push('-');
            }
            previous_was_separator = true;
        } else {
            normalized.push(character.to_ascii_lowercase());
            previous_was_separator = false;
        }
    }

    normalized
}

impl PartialSchema for NormalizedName {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        ObjectBuilder::new()
            .schema_type(SchemaType::new(Type::String))
            .pattern(Some(r"^[a-z0-9]+(?:-[a-z0-9]+)*$"))
            .into()
    }
}

impl ToSchema for NormalizedName {}

impl From<NormalizedName> for String {
    fn from(name: NormalizedName) -> Self {
        name.0
    }
}

impl TryFrom<String> for NormalizedName {
    type Error = NormalizedNameError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl<'de> Deserialize<'de> for NormalizedName {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        Self::new(String::deserialize(deserializer)?).map_err(serde::de::Error::custom)
    }
}

impl Deref for NormalizedName {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<str> for NormalizedName {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for NormalizedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_case_and_separators() {
        let cases = [
            ("Hello-World_test.file", "hello-world-test-file"),
            ("one--two__three..four", "one-two-three-four"),
        ];

        for (input, expected) in cases {
            assert_eq!(NormalizedName::new(input).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn rejects_names_outside_the_pep_503_format() {
        for invalid in ["", "-name", "name_", "two words", "naïve", "name\n"] {
            assert_eq!(
                NormalizedName::new(invalid),
                Err(NormalizedNameError::InvalidFormat),
                "accepted invalid name {invalid:?}"
            );
        }
    }

    #[test]
    fn accepts_unbounded_ascii_names() {
        let name = format!("{}-project", "a".repeat(80));
        assert_eq!(NormalizedName::new(&name).unwrap().as_str(), name);
    }
}
