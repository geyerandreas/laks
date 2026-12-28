use serde::{Deserialize, Serialize};
use std::{
    cmp::Ordering,
    fmt,
    hash::{Hash, Hasher},
    ops::Deref,
    str::FromStr,
};
use thiserror::Error;
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{ObjectBuilder, Type, schema::SchemaType},
};

/// An error encountered while validating a version.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VersionError {
    /// The version is not a valid PEP 440 version.
    #[error(transparent)]
    Parse(#[from] pep440_rs::VersionParseError),
}

/// A Python package version in its canonical form.
///
/// Construction validates versions according to
/// [PEP 440](https://packaging.python.org/en/latest/specifications/version-specifiers/)
/// and stores the normalized version. For example, `v1.0RC1` is stored as
/// `1.0rc1`.
#[derive(Debug, Clone, Serialize, Deserialize, sqlx::Type)]
#[serde(try_from = "String")]
#[sqlx(transparent)]
pub struct Version(String);

impl Version {
    /// Validates and normalizes a PEP 440 version.
    ///
    /// # Errors
    ///
    /// Returns an error if `version` is not a valid PEP 440 version.
    pub fn new(version: impl AsRef<str>) -> Result<Self, VersionError> {
        let parsed = version.as_ref().parse::<pep440_rs::Version>()?;
        Ok(Self(parsed.to_string()))
    }

    pub fn new_unchecked(version: impl AsRef<str>) -> Self {
        Self(version.as_ref().to_string())
    }

    /// Returns the canonical version as a string slice.
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the value and returns its canonical version.
    pub fn into_inner(self) -> String {
        self.0
    }

    /// Returns whether `version` is a valid PEP 440 version.
    pub fn is_valid(version: impl AsRef<str>) -> bool {
        version.as_ref().parse::<pep440_rs::Version>().is_ok()
    }

    fn as_pep440(&self) -> pep440_rs::Version {
        pep440_rs::Version::from_str(&self.0)
            .expect("Version invariant violated: inner string is valid PEP 440")
    }
}

impl PartialSchema for Version {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        ObjectBuilder::new()
            .schema_type(SchemaType::new(Type::String))
            .into()
    }
}

impl ToSchema for Version {}

impl From<Version> for String {
    fn from(version: Version) -> Self {
        version.0
    }
}

impl TryFrom<String> for Version {
    type Error = VersionError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::new(value)
    }
}

impl Deref for Version {
    type Target = str;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl AsRef<str> for Version {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for Version {
    type Err = VersionError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl Ord for Version {
    fn cmp(&self, other: &Self) -> Ordering {
        self.as_pep440().cmp(&other.as_pep440())
    }
}

impl PartialOrd for Version {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for Version {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Version {}

impl Hash for Version {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.as_pep440().hash(state);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::{BTreeSet, HashSet, hash_map::RandomState},
        hash::BuildHasher,
    };

    #[test]
    fn normalizes_pep_440_versions() {
        let cases = [
            ("v1.0RC1", "1.0rc1"),
            ("1.0-1", "1.0.post1"),
            ("1.0_dev", "1.0.dev0"),
            ("1!2.0+ABC-1", "1!2.0+abc.1"),
        ];

        for (input, expected) in cases {
            assert_eq!(Version::new(input).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn rejects_invalid_pep_440_versions() {
        for version in ["", "one", "1.0.*", "1..0", "1.0+"] {
            assert!(!Version::is_valid(version));
            assert!(Version::new(version).is_err());
        }

        for version in ["1.0", "1.0a1", "1.0.post2", "1.0.dev3", "2!1.0+local"] {
            assert!(Version::is_valid(version));
        }
    }

    #[test]
    fn compares_and_looks_up_pep_440_versions() {
        let version = Version::new("v1.0").unwrap();
        let equivalent = Version::new("1.0.0").unwrap();
        let later = Version::new("1.0.1").unwrap();
        let hasher = RandomState::new();

        assert_eq!(version, equivalent);
        assert!(version < later);
        assert_eq!(hasher.hash_one(&version), hasher.hash_one(&equivalent));

        let versions = HashSet::from([version.clone()]);
        assert!(versions.contains(&equivalent));
        assert!(!versions.contains(&later));

        let versions = BTreeSet::from([version]);
        assert!(versions.contains(&equivalent));
        assert!(!versions.contains(&later));
    }

    #[test]
    fn serde_round_trip() {
        let deserialized: Version = serde_json::from_str(r#""v1.0RC1""#).unwrap();
        assert_eq!(deserialized.as_str(), "1.0rc1");

        let serialized = serde_json::to_string(&deserialized).unwrap();
        assert_eq!(serialized, r#""1.0rc1""#);

        assert!(serde_json::from_str::<Version>(r#""invalid""#).is_err());
    }
}
