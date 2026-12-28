//! Parser and data model for the Python Core Metadata `Description-Content-Type` header.
//!
//! Implements the syntax and consumer fallback rules from the
//! [Python Packaging User Guide Core Metadata 2.6 specification][spec]
//! (introduced in Core Metadata 2.1 / PEP 566), formatted like an HTTP `Content-Type` header
//! (RFC 1341):
//!
//! ```text
//! Description-Content-Type: <type>/<subtype>; charset=<charset>[; <param_name>=<param_value> ...]
//! ```
//!
//! # Supported Values and Fallback Rules
//!
//! - **Media types (`<type>/<subtype>`)**: `text/plain`, `text/x-rst`, and `text/markdown`.
//!   Unrecognized values fall back to `text/plain` when parsed with
//!   [`DescriptionContentType::parse_lenient`].
//! - **Omitted header**: [`DescriptionContentType::default`] (and
//!   `DescriptionContentType::parse_lenient(None)`) produces `text/x-rst; charset=UTF-8`.
//!   Consumers should try rendering as reStructuredText and fall back to plain text if invalid.
//! - **`charset`**: `UTF-8` is the only legal value and is assumed when omitted.
//! - **Markdown `variant`**: Recognizes `GFM` (GitHub-flavored Markdown, per RFC 7763) and
//!   `CommonMark`. Missing or unrecognized values default to `GFM`.
//!
//! # Examples
//!
//! ```
//! # use crate::pkginfo::description_content_type::{
//! #     DescriptionContentType, DescriptionMediaType, MarkdownVariant,
//! # };
//! let parsed = DescriptionContentType::parse_lenient(Some("text/markdown"));
//! assert_eq!(
//!     parsed.media_type,
//!     DescriptionMediaType::Markdown {
//!         variant: MarkdownVariant::Gfm,
//!     }
//! );
//! assert_eq!(parsed.to_string(), "text/markdown; charset=UTF-8; variant=GFM");
//!
//! // Missing header defaults to reStructuredText.
//! let omitted = DescriptionContentType::parse_lenient(None);
//! assert_eq!(omitted.media_type, DescriptionMediaType::Rst);
//! ```
//!
//! [spec]: https://packaging.python.org/en/latest/specifications/core-metadata/#description-content-type

use std::str::FromStr;
use std::{borrow::Cow, fmt};

use serde::{Deserialize, Serialize};

/// Recognized Markdown variants for `text/markdown`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum MarkdownVariant {
    #[default]
    /// GitHub-flavored Markdown (GFM)
    Gfm,
    /// `CommonMark`.
    CommonMark,
}

impl MarkdownVariant {
    /// Returns the canonical variant token (`"GFM"` or `"CommonMark"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Gfm => "GFM",
            Self::CommonMark => "CommonMark",
        }
    }
}

impl AsRef<str> for MarkdownVariant {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for MarkdownVariant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Allowed media types (`<type>/<subtype>`) for `Description-Content-Type`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DescriptionMediaType {
    /// `text/plain`
    Plain,
    /// `text/x-rst`
    Rst,
    /// `text/markdown` with optional `variant` (defaults to `GFM`)
    Markdown { variant: MarkdownVariant },
}

impl DescriptionMediaType {
    /// Returns the `<type>/<subtype>` media type string.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Plain => "text/plain",
            Self::Rst => "text/x-rst",
            Self::Markdown { .. } => "text/markdown",
        }
    }
}

impl AsRef<str> for DescriptionMediaType {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for DescriptionMediaType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The only legal `charset` parameter value in the spec is `UTF-8`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum DescriptionCharset {
    #[default]
    /// UTF-8.
    Utf8,
}

impl DescriptionCharset {
    /// Returns the canonical charset token (`"UTF-8"`).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Utf8 => "UTF-8",
        }
    }
}

impl AsRef<str> for DescriptionCharset {
    fn as_ref(&self) -> &str {
        self.as_str()
    }
}

impl fmt::Display for DescriptionCharset {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Parsed representation of the `Description-Content-Type` header:
/// `<type>/<subtype>; charset=<charset>[; <param_name>=<param_value> ...]`
/// Serializes and deserializes as a header string using the lenient parser.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DescriptionContentType {
    /// The description's media type and Markdown variant, if applicable.
    pub media_type: DescriptionMediaType,
    /// The description's character encoding.
    pub charset: DescriptionCharset,
    /// Additional parameters, including `variant` for non-Markdown media types.
    pub extra_params: Vec<(String, String)>,
}

impl Default for DescriptionContentType {
    /// When `Description-Content-Type` is omitted, applications should try
    /// `text/x-rst; charset=UTF-8` first (and fall back to `text/plain` if invalid reST).
    fn default() -> Self {
        Self {
            media_type: DescriptionMediaType::Rst,
            charset: DescriptionCharset::Utf8,
            extra_params: Vec::new(),
        }
    }
}

impl DescriptionContentType {
    /// Parses a header value using the spec's consumer fallback rules:
    /// - Missing/empty header -> `text/x-rst; charset=UTF-8`
    /// - Unrecognized media type -> `text/plain; charset=UTF-8`
    /// - Omitted `charset` -> `UTF-8`
    /// - Missing or unrecognized Markdown `variant` -> `GFM`
    /// - Repeated Markdown `variant` parameters -> the first value is used
    pub fn parse_lenient(header: Option<&str>) -> Self {
        let Some(raw) = header.map(str::trim).filter(|s| !s.is_empty()) else {
            return Self::default();
        };

        let mut quoted = false;
        let mut escaped = false;
        let mut parts = raw.split(|c| {
            if escaped {
                escaped = false;
            } else if quoted && c == '\\' {
                escaped = true;
            } else if c == '"' {
                quoted = !quoted;
            } else if c == ';' && !quoted {
                return true;
            }
            false
        });
        let raw_media_type = parts.next().unwrap_or_default().trim().to_ascii_lowercase();

        let mut variant: Option<MarkdownVariant> = None;
        let mut extra_params = Vec::new();

        for param in parts {
            let param = param.trim();
            if param.is_empty() {
                continue;
            }
            if let Some((k, v)) = param.split_once('=') {
                let key = k.trim().to_ascii_lowercase();
                let raw_value = v.trim();
                let val = raw_value
                    .strip_prefix('"')
                    .and_then(|value| value.strip_suffix('"'))
                    .map_or_else(
                        || raw_value.to_owned(),
                        |inner| {
                            let mut escaped = false;
                            let mut value = String::new();
                            for c in inner.chars() {
                                if escaped {
                                    value.push(c);
                                    escaped = false;
                                } else if c == '\\' {
                                    escaped = true;
                                } else {
                                    value.push(c);
                                }
                            }
                            if escaped {
                                value.push('\\');
                            }
                            value
                        },
                    );

                match key.as_str() {
                    "charset" => {
                        // UTF-8 is the only legal value in the spec.
                    }
                    "variant" if raw_media_type == "text/markdown" => {
                        variant.get_or_insert_with(|| match val.to_ascii_lowercase().as_str() {
                            "commonmark" => MarkdownVariant::CommonMark,
                            _ => MarkdownVariant::Gfm,
                        });
                    }
                    _ => extra_params.push((key, val)),
                }
            }
        }

        let media_type = match raw_media_type.as_str() {
            "text/x-rst" => DescriptionMediaType::Rst,
            "text/markdown" => DescriptionMediaType::Markdown {
                variant: variant.unwrap_or_default(),
            },
            _ => DescriptionMediaType::Plain,
        };

        Self {
            media_type,
            charset: DescriptionCharset::Utf8,
            extra_params,
        }
    }

    /// Returns the canonical header as a `&'static str`, ignoring `extra_params`.
    const fn as_static_str(&self) -> &'static str {
        match self.media_type {
            DescriptionMediaType::Plain => "text/plain; charset=UTF-8",
            DescriptionMediaType::Rst => "text/x-rst; charset=UTF-8",
            DescriptionMediaType::Markdown {
                variant: MarkdownVariant::Gfm,
            } => "text/markdown; charset=UTF-8; variant=GFM",
            DescriptionMediaType::Markdown {
                variant: MarkdownVariant::CommonMark,
            } => "text/markdown; charset=UTF-8; variant=CommonMark",
        }
    }

    /// Borrows a `&'static str` when `extra_params` is empty, or allocates
    /// a formatted `String` when extra parameters are present.
    pub fn as_str(&self) -> Cow<'_, str> {
        if self.extra_params.is_empty() {
            Cow::Borrowed(self.as_static_str())
        } else {
            Cow::Owned(self.to_string())
        }
    }
}

impl FromStr for DescriptionContentType {
    type Err = std::convert::Infallible;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        Ok(Self::parse_lenient(Some(s)))
    }
}

impl Serialize for DescriptionContentType {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for DescriptionContentType {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;
        Ok(Self::parse_lenient(Some(&value)))
    }
}

impl fmt::Display for DescriptionContentType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}; charset={}", self.media_type, self.charset)?;
        if let DescriptionMediaType::Markdown { variant } = self.media_type {
            write!(f, "; variant={variant}")?;
        }

        for (k, v) in &self.extra_params {
            write!(f, "; {k}=")?;
            if !v.is_empty()
                && v.bytes()
                    .all(|c| c.is_ascii_graphic() && !b"()<>@,;:\\\"/[]?=".contains(&c))
            {
                f.write_str(v)?;
            } else {
                f.write_str("\"")?;
                for c in v.chars() {
                    if c == '"' || c == '\\' {
                        f.write_str("\\")?;
                    }
                    write!(f, "{c}")?;
                }
                f.write_str("\"")?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn omitted_or_empty_header_defaults_to_rst() {
        let expected = DescriptionContentType {
            media_type: DescriptionMediaType::Rst,
            charset: DescriptionCharset::Utf8,
            extra_params: Vec::new(),
        };

        assert_eq!(DescriptionContentType::default(), expected);
        assert_eq!(DescriptionContentType::parse_lenient(None), expected);
        assert_eq!(DescriptionContentType::parse_lenient(Some("")), expected);
        assert_eq!(DescriptionContentType::parse_lenient(Some("   ")), expected);
    }

    #[test]
    fn parses_spec_examples() {
        let plain: DescriptionContentType = "text/plain; charset=UTF-8".parse().unwrap();
        assert_eq!(plain.media_type, DescriptionMediaType::Plain);
        assert_eq!(plain.charset, DescriptionCharset::Utf8);
        assert_eq!(plain.to_string(), "text/plain; charset=UTF-8");

        let rst: DescriptionContentType = "text/x-rst; charset=UTF-8".parse().unwrap();
        assert_eq!(rst.media_type, DescriptionMediaType::Rst);
        assert_eq!(rst.to_string(), "text/x-rst; charset=UTF-8");

        let md_explicit: DescriptionContentType =
            "text/markdown; charset=UTF-8; variant=GFM".parse().unwrap();
        let md_minimal: DescriptionContentType = "text/markdown".parse().unwrap();
        assert_eq!(md_explicit, md_minimal);
        assert_eq!(
            md_minimal.media_type,
            DescriptionMediaType::Markdown {
                variant: MarkdownVariant::Gfm,
            }
        );
        assert_eq!(
            md_minimal.to_string(),
            "text/markdown; charset=UTF-8; variant=GFM"
        );
    }

    #[test]
    fn parses_commonmark_and_falls_back_on_unknown_variant() {
        let cm: DescriptionContentType = "TEXT/MARKDOWN; Variant=\"CommonMark\"".parse().unwrap();
        assert_eq!(
            cm.media_type,
            DescriptionMediaType::Markdown {
                variant: MarkdownVariant::CommonMark,
            }
        );
        assert_eq!(
            cm.to_string(),
            "text/markdown; charset=UTF-8; variant=CommonMark"
        );

        let unknown_variant: DescriptionContentType =
            "text/markdown; variant=MultiMarkdown".parse().unwrap();
        assert_eq!(
            unknown_variant.media_type,
            DescriptionMediaType::Markdown {
                variant: MarkdownVariant::Gfm,
            }
        );
    }

    #[test]
    fn unrecognized_media_type_falls_back_to_plain() {
        let parsed: DescriptionContentType = "text/html; charset=UTF-8".parse().unwrap();
        assert_eq!(parsed.media_type, DescriptionMediaType::Plain);
        assert_eq!(parsed.to_string(), "text/plain; charset=UTF-8");
    }

    #[test]
    fn preserves_extra_parameters() {
        let parsed: DescriptionContentType = "text/plain; charset=UTF-8; Foo=bar; baz=\"qux\""
            .parse()
            .unwrap();
        assert_eq!(
            parsed.extra_params,
            vec![
                ("foo".to_string(), "bar".to_string()),
                ("baz".to_string(), "qux".to_string()),
            ]
        );
        assert_eq!(
            parsed.to_string(),
            "text/plain; charset=UTF-8; foo=bar; baz=qux"
        );
    }

    #[test]
    fn ignores_malformed_parameters_missing_equals() {
        let parsed: DescriptionContentType =
            "text/markdown; standalone_token; variant=CommonMark; another"
                .parse()
                .unwrap();

        assert_eq!(
            parsed.media_type,
            DescriptionMediaType::Markdown {
                variant: MarkdownVariant::CommonMark,
            }
        );
        assert_eq!(parsed.charset, DescriptionCharset::Utf8);
        assert!(parsed.extra_params.is_empty());
        assert_eq!(
            parsed.to_string(),
            "text/markdown; charset=UTF-8; variant=CommonMark"
        );
    }

    #[test]
    fn handles_trailing_and_repeated_semicolons() {
        let parsed: DescriptionContentType = "text/plain; ; charset=UTF-8; ; foo=bar;   ;"
            .parse()
            .unwrap();

        assert_eq!(parsed.media_type, DescriptionMediaType::Plain);
        assert_eq!(parsed.charset, DescriptionCharset::Utf8);
        assert_eq!(
            parsed.extra_params,
            vec![("foo".to_string(), "bar".to_string())]
        );
        assert_eq!(parsed.to_string(), "text/plain; charset=UTF-8; foo=bar");
    }

    #[test]
    fn normalizes_non_utf8_charset_to_utf8() {
        let parsed: DescriptionContentType = "text/x-rst; charset=ISO-8859-1".parse().unwrap();

        assert_eq!(parsed.media_type, DescriptionMediaType::Rst);
        assert_eq!(parsed.charset, DescriptionCharset::Utf8);
        assert!(parsed.extra_params.is_empty());
        assert_eq!(parsed.to_string(), "text/x-rst; charset=UTF-8");
    }

    #[test]
    fn preserves_non_markdown_variants_and_uses_first_markdown_variant() {
        for header in [
            "text/plain; variant=GFM; variant=CommonMark",
            "text/x-rst; variant=GFM; variant=CommonMark",
            "text/html; variant=GFM; variant=CommonMark",
        ] {
            let parsed: DescriptionContentType = header.parse().unwrap();
            assert_eq!(
                parsed.extra_params,
                vec![
                    ("variant".to_string(), "GFM".to_string()),
                    ("variant".to_string(), "CommonMark".to_string()),
                ]
            );
            assert_eq!(
                parsed
                    .to_string()
                    .parse::<DescriptionContentType>()
                    .unwrap(),
                parsed
            );
        }

        for (header, expected) in [
            (
                "text/markdown; variant=CommonMark; variant=invalid",
                MarkdownVariant::CommonMark,
            ),
            (
                "text/markdown; variant=invalid; variant=CommonMark",
                MarkdownVariant::Gfm,
            ),
        ] {
            let parsed: DescriptionContentType = header.parse().unwrap();
            assert_eq!(
                parsed.media_type,
                DescriptionMediaType::Markdown { variant: expected }
            );
            assert!(parsed.extra_params.is_empty());
        }
    }

    #[test]
    fn quoted_parameters_round_trip() {
        let header = r#"text/plain; a="semi; equals= and spaces "; b="quote \" and slash \\"; c=""; d="\"edge\"""#;
        let parsed: DescriptionContentType = header.parse().unwrap();
        assert_eq!(
            parsed.extra_params,
            vec![
                ("a".into(), "semi; equals= and spaces ".into()),
                ("b".into(), "quote \" and slash \\".into()),
                ("c".into(), String::new()),
                ("d".into(), "\"edge\"".into()),
            ]
        );
        assert_eq!(
            parsed
                .to_string()
                .parse::<DescriptionContentType>()
                .unwrap(),
            parsed
        );
    }

    #[test]
    fn string_apis_and_serde_use_canonical_header() {
        let plain = DescriptionContentType::parse_lenient(Some("text/plain"));
        assert!(matches!(
            plain.as_str(),
            Cow::Borrowed("text/plain; charset=UTF-8")
        ));
        assert_eq!(plain.media_type.as_str(), "text/plain");
        assert_eq!(plain.media_type.as_ref(), "text/plain");
        assert_eq!(plain.media_type.to_string(), "text/plain");
        assert_eq!(plain.charset.as_str(), "UTF-8");
        assert_eq!(plain.charset.as_ref(), "UTF-8");
        assert_eq!(MarkdownVariant::CommonMark.as_str(), "CommonMark");
        assert_eq!(MarkdownVariant::CommonMark.as_ref(), "CommonMark");

        let with_params: DescriptionContentType =
            r#"text/markdown; variant=CommonMark; title="a; b""#
                .parse()
                .unwrap();
        assert!(matches!(with_params.as_str(), Cow::Owned(_)));
        let json = serde_json::to_value(&with_params).unwrap();
        assert_eq!(json, with_params.to_string());
        assert_eq!(
            serde_json::from_value::<DescriptionContentType>(json).unwrap(),
            with_params
        );
        assert!(serde_json::from_str::<DescriptionContentType>("{}").is_err());

        let metadata = crate::pkginfo::Metadata {
            description_content_type: with_params,
            ..Default::default()
        };
        let json = serde_json::to_value(&metadata).unwrap();
        assert_eq!(
            json["description_content_type"],
            metadata.description_content_type.to_string()
        );
        assert_eq!(
            serde_json::from_value::<crate::pkginfo::Metadata>(json).unwrap(),
            metadata
        );
    }
}
