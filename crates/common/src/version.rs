#![allow(clippy::disallowed_types)]

use serde::{Deserialize, Serialize};
use sqlx::{Database, Decode, Encode, Type, encode::IsNull, error::BoxDynError};
use std::{fmt, str::FromStr};
use thiserror::Error;
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{ObjectBuilder, Type as SchemaTypeName, schema::SchemaType},
};

/// An error encountered while validating a version.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VersionError {
    /// The version is not a valid PEP 440 version.
    #[error(transparent)]
    Parse(#[from] pep440_rs::VersionParseError),
}

/// An error encountered while validating a version specifier.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum VersionSpecifierError {
    /// The specifier is not a valid PEP 440 version specifier.
    #[error(transparent)]
    Parse(<pep440_rs::VersionSpecifier as FromStr>::Err),
}

/// A normalized Python package version, parsed according to PEP 440.
///
/// Use [`fmt::Display`] or [`Self::into_inner`] for its string representation.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Version(pep440_rs::Version);

impl Version {
    /// Validates and normalizes a PEP 440 version.
    ///
    /// # Errors
    ///
    /// Returns an error if `version` is not a valid PEP 440 version.
    pub fn new(version: impl AsRef<str>) -> Result<Self, VersionError> {
        Ok(Self(version.as_ref().parse()?))
    }

    /// Returns the epoch component.
    #[must_use]
    pub fn epoch(&self) -> u64 {
        self.0.epoch()
    }

    /// Returns the release components.
    #[must_use]
    pub fn release(&self) -> &[u64] {
        self.0.release()
    }

    /// Returns whether this version is a prerelease or development release.
    #[must_use]
    pub fn any_prerelease(&self) -> bool {
        self.0.any_prerelease()
    }

    /// Returns whether this version is stable.
    #[must_use]
    pub fn is_stable(&self) -> bool {
        self.0.is_stable()
    }

    /// Returns whether this version has a local segment.
    #[must_use]
    pub fn is_local(&self) -> bool {
        self.0.is_local()
    }
}

/// A single PEP 440 version constraint, such as `>=1.0` or `==1.*`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(transparent)]
pub struct VersionSpecifier(pep440_rs::VersionSpecifier);

impl VersionSpecifier {
    /// Parses a single PEP 440 version specifier.
    ///
    /// # Errors
    ///
    /// Returns an error if `specifier` is not a valid PEP 440 specifier.
    pub fn new(specifier: impl AsRef<str>) -> Result<Self, VersionSpecifierError> {
        Ok(Self(
            specifier
                .as_ref()
                .parse()
                .map_err(VersionSpecifierError::Parse)?,
        ))
    }

    /// Returns whether the version satisfies this specifier.
    #[must_use]
    pub fn contains(&self, version: &Version) -> bool {
        self.0.contains(&version.0)
    }

    /// Returns the version component of this specifier.
    #[must_use]
    pub fn version(&self) -> Version {
        Version(self.0.version().clone())
    }

    /// Returns whether the specifier's version is a prerelease.
    #[must_use]
    pub fn any_prerelease(&self) -> bool {
        self.0.any_prerelease()
    }
}

macro_rules! impl_version_traits {
    ($name:ident, $error:ident) => {
        impl $name {
            /// Returns whether the input is valid.
            #[must_use]
            pub fn is_valid(value: impl AsRef<str>) -> bool {
                Self::new(value).is_ok()
            }

            /// Consumes the value and returns its normalized string representation.
            #[must_use]
            pub fn into_inner(self) -> String {
                self.to_string()
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                self.0.fmt(f)
            }
        }

        impl FromStr for $name {
            type Err = $error;

            fn from_str(value: &str) -> Result<Self, Self::Err> {
                Self::new(value)
            }
        }

        impl TryFrom<String> for $name {
            type Error = $error;

            fn try_from(value: String) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl TryFrom<&str> for $name {
            type Error = $error;

            fn try_from(value: &str) -> Result<Self, Self::Error> {
                Self::new(value)
            }
        }

        impl From<$name> for String {
            fn from(value: $name) -> Self {
                value.to_string()
            }
        }

        impl PartialSchema for $name {
            fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
                ObjectBuilder::new()
                    .schema_type(SchemaType::new(SchemaTypeName::String))
                    .into()
            }
        }

        impl ToSchema for $name {}

        impl<DB: Database> Type<DB> for $name
        where
            String: Type<DB>,
        {
            fn type_info() -> DB::TypeInfo {
                <String as Type<DB>>::type_info()
            }

            fn compatible(ty: &DB::TypeInfo) -> bool {
                <String as Type<DB>>::compatible(ty)
            }
        }

        impl<'q, DB: Database> Encode<'q, DB> for $name
        where
            String: Encode<'q, DB>,
        {
            fn encode_by_ref(&self, buf: &mut DB::ArgumentBuffer) -> Result<IsNull, BoxDynError> {
                <String as Encode<'q, DB>>::encode(self.to_string(), buf)
            }
        }

        impl<'r, DB: Database> Decode<'r, DB> for $name
        where
            String: Decode<'r, DB>,
        {
            fn decode(value: DB::ValueRef<'r>) -> Result<Self, BoxDynError> {
                Ok(Self::new(<String as Decode<'r, DB>>::decode(value)?)?)
            }
        }
    };
}

impl_version_traits!(Version, VersionError);
impl_version_traits!(VersionSpecifier, VersionSpecifierError);

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        collections::{BTreeSet, HashSet, hash_map::RandomState},
        hash::BuildHasher,
    };

    #[test]
    fn normalizes_pep_440_versions() {
        for (input, expected) in [
            ("v1.0RC1", "1.0rc1"),
            ("1.0-1", "1.0.post1"),
            ("1.0_dev", "1.0.dev0"),
            ("1!2.0+ABC-1", "1!2.0+abc.1"),
        ] {
            assert_eq!(Version::new(input).unwrap().to_string(), expected);
        }
    }

    #[test]
    fn rejects_invalid_pep_440_versions() {
        for version in ["", "one", "1.0.*", "1..0", "1.0+"] {
            assert!(!Version::is_valid(version));
            assert!(Version::new(version).is_err());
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
        assert!(HashSet::from([version.clone()]).contains(&equivalent));
        assert!(BTreeSet::from([version]).contains(&equivalent));
    }

    #[test]
    fn specifiers_match_pep_440_versions() {
        let specifier = VersionSpecifier::new("==1.*").unwrap();
        assert!(specifier.contains(&Version::new("1.5").unwrap()));
        assert!(!specifier.contains(&Version::new("2.0").unwrap()));
        assert_eq!(specifier.version(), Version::new("1").unwrap());
        assert!(VersionSpecifier::new(">=1.0,<2.0").is_err());
        assert!(VersionSpecifier::new("not a specifier").is_err());
        assert!(VersionSpecifier::new(">=1.0rc1").unwrap().any_prerelease());
    }

    #[test]
    fn serde_round_trip() {
        let version: Version = serde_json::from_str(r#""v1.0RC1""#).unwrap();
        assert_eq!(serde_json::to_string(&version).unwrap(), r#""1.0rc1""#);
        assert!(serde_json::from_str::<Version>(r#""invalid""#).is_err());

        let specifier: VersionSpecifier = serde_json::from_str(r#""== 1.*""#).unwrap();
        assert_eq!(serde_json::to_string(&specifier).unwrap(), r#""==1.*""#);
        assert!(serde_json::from_str::<VersionSpecifier>(r#""invalid""#).is_err());
    }

    #[test]
    fn openapi_schemas_are_strings() {
        for schema in [Version::schema(), VersionSpecifier::schema()] {
            assert_eq!(serde_json::to_value(schema).unwrap()["type"], "string");
        }
    }
}
