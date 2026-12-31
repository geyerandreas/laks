use serde::{Deserialize, Serialize};
use std::{borrow::Borrow, fmt, ops::Deref, str::FromStr};
use thiserror::Error;
use utoipa::{
    PartialSchema, ToSchema,
    openapi::{ObjectBuilder, Type, schema::SchemaType},
};

/// An error encountered while validating a distribution name.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NormalizedNameError {
    /// The name is empty.
    #[error("name cannot be empty")]
    Empty,
    /// The name starts with a character other than an ASCII letter or digit.
    #[error("name cannot start with '{0}'")]
    InvalidStart(char),
    /// The name ends with a character other than an ASCII letter or digit.
    #[error("name cannot end with '{0}'")]
    InvalidEnd(char),
    /// The name contains a character other than an ASCII letter, digit, `.`, `_`, or `-`.
    ///
    /// The index is the zero-based character position in the input.
    #[error("name contains invalid character '{char}' at index {index}")]
    InvalidCharacter { char: char, index: usize },
}

/// ECMA-262 compatible pattern for `OpenAPI` (uses `$` instead of `\z` and allows both cases).
const OPENAPI_PATTERN: &str = r"^([A-Za-z0-9]|[A-Za-z0-9][A-Za-z0-9._-]*[A-Za-z0-9])$";

/// A Python distribution name in its canonical form.
///
/// Construction validates the [PyPA name format](https://packaging.python.org/en/latest/specifications/name-normalization/)
/// (approved by [PEP 508](https://peps.python.org/pep-0508/#names)) and normalizes
/// it as specified by [PEP 503](https://peps.python.org/pep-0503/#normalized-names):
/// ASCII letters are lowercased, and each run of `.`, `-`, and `_` becomes a
/// single `-`. For example, `Friendly_Bard` is stored as `friendly-bard`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct NormalizedName(String);

impl NormalizedName {
    /// Validates and normalizes a distribution name.
    ///
    /// # Errors
    ///
    /// Returns an error if `name` is empty, does not begin or end with an ASCII
    /// letter or digit, or contains a character outside the permitted name format.
    pub fn new(name: impl AsRef<str>) -> Result<Self, NormalizedNameError> {
        let name = name.as_ref();
        validate(name)?;
        Ok(Self(normalize(name)))
    }

    /// Returns the canonical name as a string slice.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Consumes the value and returns its canonical name.
    #[must_use]
    pub fn into_inner(self) -> String {
        self.0
    }

    /// Constructs a value from a name that is already valid and canonical.
    ///
    /// Unlike [`Self::new`], this does not normalize the input. The caller must
    /// ensure that the name is valid and already in canonical form.
    ///
    /// # Panics
    ///
    /// Panics in debug builds if `name` is invalid or is not in canonical form.
    pub fn from_unchecked(name: impl Into<String>) -> Self {
        let name = name.into();
        debug_assert!(
            Self::is_valid(&name) && name == normalize(&name),
            "from_unchecked called with non-normalized name: {name:?}"
        );
        Self(name)
    }

    /// Returns whether `name` has the permitted distribution-name format.
    ///
    /// This checks the input spelling but does not require it to already be
    /// canonical; valid uppercase letters and separator variants are accepted.
    pub fn is_valid(name: impl AsRef<str>) -> bool {
        validate(name.as_ref()).is_ok()
    }
}

fn validate(name: &str) -> Result<(), NormalizedNameError> {
    let mut chars = name.chars();

    let Some(first) = chars.next() else {
        return Err(NormalizedNameError::Empty);
    };

    if !first.is_ascii_alphanumeric() {
        return Err(NormalizedNameError::InvalidStart(first));
    }

    if let Some(last) = chars.next_back() {
        if !last.is_ascii_alphanumeric() {
            return Err(NormalizedNameError::InvalidEnd(last));
        }

        // Only middle characters remain in `chars`
        for (i, c) in chars.enumerate() {
            if !c.is_ascii_alphanumeric() && c != '-' && c != '_' && c != '.' {
                return Err(NormalizedNameError::InvalidCharacter {
                    char: c,
                    index: i.saturating_add(1),
                });
            }
        }
    }

    Ok(())
}

fn normalize(name: &str) -> String {
    let mut result = String::with_capacity(name.len());
    let mut previous_was_separator = false;

    for b in name.bytes() {
        match b {
            b'-' | b'_' | b'.' => {
                if !previous_was_separator {
                    result.push('-');
                    previous_was_separator = true;
                }
            }
            _ => {
                result.push(char::from(b).to_ascii_lowercase());
                previous_was_separator = false;
            }
        }
    }

    result
}

impl PartialSchema for NormalizedName {
    fn schema() -> utoipa::openapi::RefOr<utoipa::openapi::schema::Schema> {
        ObjectBuilder::new()
            .schema_type(SchemaType::new(Type::String))
            .pattern(Some(OPENAPI_PATTERN))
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

impl TryFrom<&str> for NormalizedName {
    type Error = NormalizedNameError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        Self::new(value)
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

impl From<&NormalizedName> for String {
    fn from(name: &NormalizedName) -> Self {
        name.0.clone()
    }
}

impl fmt::Display for NormalizedName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl FromStr for NormalizedName {
    type Err = NormalizedNameError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Self::new(s)
    }
}

impl Borrow<str> for NormalizedName {
    fn borrow(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    const VALID_NAMES: &[&str] = &[
        "friendly-bard",
        "Friendly-Bard",
        "FRIENDLY-BARD",
        "friendly.bard",
        "friendly_bard",
        "friendly--bard",
        "FrIeNdLy-._.-bArD",
    ];

    #[test]
    fn test_normalization() {
        for variant in VALID_NAMES {
            assert_eq!(normalize(variant), "friendly-bard");
        }
    }

    #[test]
    fn test_is_valid() {
        for variant in VALID_NAMES {
            assert!(NormalizedName::is_valid(variant));
        }
    }

    #[test]
    fn normalizes_case_and_separators() {
        let cases = [
            ("Hello-World_test.file", "hello-world-test-file"),
            ("one--two__three..four", "one-two-three-four"),
            ("a", "a"),
        ];

        for (input, expected) in cases {
            assert_eq!(NormalizedName::new(input).unwrap().as_str(), expected);
        }
    }

    #[test]
    fn rejects_names_outside_the_pep_503_format() {
        assert_eq!(NormalizedName::new(""), Err(NormalizedNameError::Empty));
        assert_eq!(
            NormalizedName::new("-name"),
            Err(NormalizedNameError::InvalidStart('-'))
        );
        assert_eq!(
            NormalizedName::new("name_"),
            Err(NormalizedNameError::InvalidEnd('_'))
        );
        assert_eq!(
            NormalizedName::new("two words"),
            Err(NormalizedNameError::InvalidCharacter {
                char: ' ',
                index: 3,
            })
        );
        assert_eq!(
            NormalizedName::new("naïve"),
            Err(NormalizedNameError::InvalidCharacter {
                char: 'ï',
                index: 2,
            })
        );
        assert_eq!(
            NormalizedName::new("name\n"),
            Err(NormalizedNameError::InvalidEnd('\n'))
        );
        assert_eq!(
            NormalizedName::new("name\r"),
            Err(NormalizedNameError::InvalidEnd('\r'))
        );
        assert_eq!(
            NormalizedName::new("na\nme"),
            Err(NormalizedNameError::InvalidCharacter {
                char: '\n',
                index: 2
            })
        );
        assert_eq!(
            NormalizedName::new("n\\ame"),
            Err(NormalizedNameError::InvalidCharacter {
                char: '\\',
                index: 1
            })
        );
    }

    #[test]
    fn accepts_unbounded_ascii_names() {
        let name = format!("{}-project", "a".repeat(80));
        assert_eq!(NormalizedName::new(&name).unwrap().as_str(), name);
    }

    #[test]
    fn supports_borrow_lookup() {
        let mut set = HashSet::new();
        set.insert(NormalizedName::new("Friendly_Bard").unwrap());

        assert!(set.contains("friendly-bard"));
        assert!(!set.contains("Friendly_Bard"));
    }

    #[test]
    fn serde_round_trip() {
        // Deserialization normalizes and validates
        let deserialized: NormalizedName = serde_json::from_str(r#""FrIeNdLy_BaRd""#).unwrap();
        assert_eq!(deserialized.as_str(), "friendly-bard");

        // Serialization outputs the normalized string
        let serialized = serde_json::to_string(&deserialized).unwrap();
        assert_eq!(serialized, r#""friendly-bard""#);

        // Invalid names fail deserialization
        let err = serde_json::from_str::<NormalizedName>(r#""-invalid""#).unwrap_err();
        assert!(err.to_string().contains("name cannot start with '-'"));
    }
}
