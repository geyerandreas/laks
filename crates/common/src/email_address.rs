use std::{borrow::Cow, fmt::Display, hash::Hash, str::FromStr};

use serde::{Deserialize, Serialize};
use sqlx::{Database, Decode, Encode, Type, encode::IsNull, error::BoxDynError};
use thiserror::Error;

const AT: char = '@';
const DOT: char = '.';

const LOCAL_PART_MAX_LENGTH: usize = 64;
// see: https://www.rfc-editor.org/errata_search.php?rfc=3696&eid=1690
const DOMAIN_MAX_LENGTH: usize = 254;
const SUB_DOMAIN_MAX_LENGTH: usize = 63;

const DISPLAY_SEP: &str = " <";
const DISPLAY_START: char = '<';
const DISPLAY_END: char = '>';

const SP: char = ' ';
const HTAB: char = '\t';
const ESC: char = '\\';

const DQUOTE: char = '"';
const LBRACKET: char = '[';
const RBRACKET: char = ']';

#[derive(Debug, Clone, PartialEq, Error)]
pub enum Error {
    #[error(
        "The separator character between `local-part` and `domain` (character: '@') was missing."
    )]
    MissingSeparator,
    #[error("An email enclosed within <...> is missing the final '>'.")]
    MissingEndBracket,
    #[error("Display name was supplied, but is unsupported by parser configuration.")]
    UnsupportedDisplayName,
    #[error("Display name was not supplied, but email starts with '<'.")]
    MissingDisplayName,
    #[error("An invalid character was found in some component of the address.")]
    InvalidCharacter,
    #[error("The `local-part` is an empty string.")]
    LocalPartEmpty,
    #[error("The `local-part` is too long.")]
    LocalPartTooLong,
    #[error("The `domain` is an empty string.")]
    DomainEmpty,
    #[error("The `domain` is too long.")]
    DomainTooLong,
    #[error("The `sub-domain` within the `domain` is empty.")]
    SubDomainEmpty,
    #[error("A `sub-domain` within the `domain` is too long.")]
    SubDomainTooLong,
    #[error("Too few `sub-domain`s in `domain`.")]
    DomainTooFew,
    #[error("Invalid placement of the domain separator (character: '.').")]
    DomainInvalidSeparator,
    #[error("A `domain-literal` was supplied, but is unsupported by parser configuration.")]
    UnsupportedDomainLiteral,
}

#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
#[serde(transparent)]
#[schema(format = Email)]
pub struct EmailAddress(String);

impl Display for EmailAddress {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Ord for EmailAddress {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.with_lowercase_domain()
            .cmp(&other.with_lowercase_domain())
    }
}

impl PartialOrd for EmailAddress {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Hash for EmailAddress {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        let (left, right) = split_at(&self.0).unwrap();
        left.hash(state);
        // Avoid allocating if right is already lowercase ASCII.
        if right
            .chars()
            .all(|char| !char.is_ascii() || char.is_ascii_lowercase())
        {
            right.hash(state)
        } else {
            right.to_ascii_lowercase().hash(state);
        }
    }
}

impl PartialEq for EmailAddress {
    fn eq(&self, other: &Self) -> bool {
        self.with_lowercase_domain() == other.with_lowercase_domain()
    }
}

impl AsRef<str> for EmailAddress {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<EmailAddress> for String {
    fn from(email: EmailAddress) -> Self {
        email.0
    }
}

impl FromStr for EmailAddress {
    type Err = Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        parse_address(s, Default::default())
    }
}

impl<DB: Database> Type<DB> for EmailAddress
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

impl<'a, DB: Database> Encode<'a, DB> for EmailAddress
where
    String: Encode<'a, DB>,
{
    fn encode_by_ref(
        &self,
        buf: &mut <DB as Database>::ArgumentBuffer,
    ) -> Result<IsNull, BoxDynError> {
        <String as Encode<'a, DB>>::encode_by_ref(&self.0, buf)
    }

    fn produces(&self) -> Option<DB::TypeInfo> {
        <String as Encode<'a, DB>>::produces(&self.0)
    }

    fn size_hint(&self) -> usize {
        <String as Encode<'a, DB>>::size_hint(&self.0)
    }
}

impl<'a, DB: Database> Decode<'a, DB> for EmailAddress
where
    String: Decode<'a, DB>,
{
    fn decode(value: <DB as Database>::ValueRef<'a>) -> Result<Self, BoxDynError> {
        Ok(Self::from_str(&<String as Decode<'a, DB>>::decode(value)?)?)
    }
}

impl Eq for EmailAddress {}

impl<'de> Deserialize<'de> for EmailAddress {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: serde::Deserializer<'de>,
    {
        let s = String::deserialize(deserializer)?;
        Self::from_str(&s).map_err(serde::de::Error::custom)
    }
}

impl EmailAddress {
    /// Parses an email address using the provided options.
    pub fn parse_with_options(address: &str, options: Options) -> Result<Self, Error> {
        parse_address(address, options)
    }

    /// Creates an `EmailAddress` without checking if the email is valid. Only
    /// call this method if the address is known to be valid.
    ///
    /// ```
    /// use laks_common::email_address::EmailAddress;
    ///
    /// let email = EmailAddress::new_unchecked("john.doe@example.com");
    ///
    /// assert_eq!("John Doe <john.doe@example.com>", email.to_display("John Doe"));
    /// ```
    pub fn new_unchecked(address: impl Into<String>) -> Self {
        Self(address.into())
    }

    ///
    /// Determine whether the `address` string is a valid email address. Note this is equivalent to
    /// the following:
    ///
    /// ```rust
    /// use laks_common::email_address::*;
    /// use std::str::FromStr;
    ///
    /// assert_eq!(true, EmailAddress::is_valid("johnstonskj@gmail.com"));
    /// ```
    ///
    pub fn is_valid(address: &str) -> bool {
        Self::from_str(address).is_ok()
    }

    /// Return a string formatted as a display email with the user name. This is commonly used
    /// in email headers and other locations where a display name is associated with the
    /// address.
    ///
    /// ```
    /// use laks_common::email_address::EmailAddress;
    /// use std::str::FromStr;
    ///
    /// assert_eq!(
    ///     EmailAddress::from_str("name@example.org").unwrap().to_display("My Name"),
    ///     String::from("My Name <name@example.org>")
    /// );
    /// ```
    ///
    pub fn to_display(&self, display_name: &str) -> String {
        format!("{} <{}>", display_name, self)
    }

    /// Get a canonical version of this email address which can be compared with others.
    ///
    /// This returns a Cow to avoid allocating a replacement String in the hopefully common
    /// case of lowercase input domains.
    ///
    /// ```
    /// use laks_common::email_address::EmailAddress;
    /// use std::str::FromStr;
    ///
    /// let email = EmailAddress::from_str("John.Doe@Example.com").unwrap();
    /// assert_eq!("John.Doe@example.com", email.with_lowercase_domain());
    /// ```
    pub fn with_lowercase_domain<'a>(&'a self) -> Cow<'a, str> {
        let (left, right) = split_at(&self.0).unwrap();
        if right
            .chars()
            .all(|char| !char.is_ascii() || char.is_ascii_lowercase())
        {
            Cow::Borrowed(&self.0)
        } else {
            Cow::Owned(format!("{}@{}", left, right.to_ascii_lowercase()))
        }
    }

    ///
    /// Returns the entire email address as a string reference.
    ///
    pub fn as_str(&self) -> &str {
        self.as_ref()
    }
}

fn split_at(address: &str) -> Result<(&str, &str), Error> {
    match address.rsplit_once(AT) {
        None => Err(Error::MissingSeparator),
        Some(left_right) => Ok(left_right),
    }
}

fn split_parts(address: &str) -> Result<(&str, &str, &str), Error> {
    let (display, email) = split_display_email(address)?;
    let (local_part, domain) = split_at(email)?;
    Ok((local_part, domain, display))
}

fn split_display_email(text: &str) -> Result<(&str, &str), Error> {
    match find_display_separator(text) {
        None => Ok(("", text)),
        Some(index) => {
            let left = &text[..index];
            let right = &text[index + DISPLAY_SEP.len()..];
            let right = right.trim();
            if !right.ends_with(DISPLAY_END) {
                Err(Error::MissingEndBracket)
            } else {
                let email = &right[0..right.len() - 1];
                let display_name = left.trim();

                Ok((display_name, email))
            }
        }
    }
}

fn find_display_separator(text: &str) -> Option<usize> {
    let mut in_quote = false;
    let mut escaped = false;
    let mut separator = None;

    for (index, c) in text.char_indices() {
        if !in_quote && text[index..].starts_with(DISPLAY_SEP) {
            separator = Some(index);
        }

        if escaped {
            escaped = false;
        } else if in_quote && c == ESC {
            escaped = true;
        } else if c == DQUOTE {
            in_quote = !in_quote;
        }
    }

    separator
}

fn parse_address(address: &str, options: Options) -> Result<EmailAddress, Error> {
    //
    // Deals with cases of '@' in `local-part`, if it is quoted they are legal, if
    // not then they'll return an `InvalidCharacter` error later.
    //
    let (local_part, domain, display) = split_parts(address)?;
    match (
        display.is_empty(),
        local_part.starts_with(DISPLAY_START),
        options.allow_display_text,
    ) {
        (false, _, false) => Err(Error::UnsupportedDisplayName),
        (true, true, true) => Err(Error::MissingDisplayName),
        (true, true, false) => Err(Error::InvalidCharacter),
        _ => {
            parse_local_part(local_part, options)?;
            parse_domain(domain, options)?;
            Ok(EmailAddress(address.to_owned()))
        }
    }
}

fn parse_local_part(part: &str, options: Options) -> Result<(), Error> {
    if part.is_empty() {
        Err(Error::LocalPartEmpty)
    } else if part.len() > LOCAL_PART_MAX_LENGTH && !options.allow_long_local_parts {
        Err(Error::LocalPartTooLong)
    } else if part.starts_with(DQUOTE) && part.ends_with(DQUOTE) {
        // <= to handle `part` = `"` (single quote).
        if part.len() <= 2 {
            Err(Error::LocalPartEmpty)
        } else {
            parse_quoted_local_part(&part[1..part.len() - 1])
        }
    } else {
        parse_unquoted_local_part(part)
    }
}

fn parse_quoted_local_part(part: &str) -> Result<(), Error> {
    if is_qcontent(part) {
        Ok(())
    } else {
        Err(Error::InvalidCharacter)
    }
}

fn parse_unquoted_local_part(part: &str) -> Result<(), Error> {
    if is_dot_atom_text(part) {
        Ok(())
    } else {
        Err(Error::InvalidCharacter)
    }
}

fn is_atext(c: char) -> bool {
    c.is_alphanumeric()
        || c == '!'
        || c == '#'
        || c == '$'
        || c == '%'
        || c == '&'
        || c == '\''
        || c == '*'
        || c == '+'
        || c == '-'
        || c == '/'
        || c == '='
        || c == '?'
        || c == '^'
        || c == '_'
        || c == '`'
        || c == '{'
        || c == '|'
        || c == '}'
        || c == '~'
        || !c.is_ascii()
}

fn is_atom(s: &str) -> bool {
    !s.is_empty() && s.chars().all(is_atext)
}

fn is_dot_atom_text(s: &str) -> bool {
    s.split(DOT).all(is_atom)
}

fn is_vchar(c: char) -> bool {
    ('\x21'..='\x7E').contains(&c)
}

fn is_wsp(c: char) -> bool {
    c == SP || c == HTAB
}

fn is_qtext_char(c: char) -> bool {
    c == '\x21' || ('\x23'..='\x5B').contains(&c) || ('\x5D'..='\x7E').contains(&c) || !c.is_ascii()
}

fn is_qcontent(s: &str) -> bool {
    let mut char_iter = s.chars();
    while let Some(c) = &char_iter.next() {
        if c == &ESC {
            // quoted-pair
            match char_iter.next() {
                Some(c2) if is_vchar(c2) => (),
                _ => return false,
            }
        } else if !(is_wsp(*c) || is_qtext_char(*c)) {
            // qtext
            return false;
        }
    }
    true
}

fn is_dtext_char(c: char) -> bool {
    ('\x21'..='\x5A').contains(&c) || ('\x5E'..='\x7E').contains(&c) || !c.is_ascii()
}

fn parse_domain(part: &str, options: Options) -> Result<(), Error> {
    if part.is_empty() {
        Err(Error::DomainEmpty)
    } else if part.len() > DOMAIN_MAX_LENGTH {
        Err(Error::DomainTooLong)
    } else if part.starts_with(LBRACKET) && part.ends_with(RBRACKET) {
        if options.allow_domain_literal {
            parse_literal_domain(&part[1..part.len() - 1])
        } else {
            Err(Error::UnsupportedDomainLiteral)
        }
    } else {
        parse_text_domain(part, options)
    }
}

fn parse_text_domain(part: &str, options: Options) -> Result<(), Error> {
    let mut sub_domains = 0;

    for sub_part in part.split(DOT) {
        // As per https://www.rfc-editor.org/rfc/rfc1034#section-3.5
        // and https://html.spec.whatwg.org/multipage/input.html#valid-e-mail-address,
        // at least one character must exist in a `subdomain`/`label` part of the domain
        if sub_part.is_empty() {
            return Err(Error::SubDomainEmpty);
        }

        // As per https://www.rfc-editor.org/rfc/rfc1034#section-3.5,
        // the domain label needs to start with a `letter`;
        // however, https://html.spec.whatwg.org/multipage/input.html#valid-e-mail-address
        // specifies a label can start
        // with a `let-dig` (letter or digit), so we allow the wider range

        if !sub_part.starts_with(char::is_alphanumeric) {
            return Err(Error::InvalidCharacter);
        }
        // Both specifications mentioned above require the last character to be a
        // `let-dig` (letter or digit)
        if !sub_part.ends_with(char::is_alphanumeric) {
            return Err(Error::InvalidCharacter);
        }

        if sub_part.len() > SUB_DOMAIN_MAX_LENGTH {
            return Err(Error::SubDomainTooLong);
        }

        if !is_atom(sub_part) {
            return Err(Error::InvalidCharacter);
        }

        sub_domains += 1;
    }

    if sub_domains < options.minimum_sub_domains {
        Err(Error::DomainTooFew)
    } else {
        Ok(())
    }
}

fn parse_literal_domain(part: &str) -> Result<(), Error> {
    if part.chars().all(is_dtext_char) {
        return Ok(());
    }
    Err(Error::InvalidCharacter)
}

/// Struct of options that can be configured when parsing with `parse_with_options`.
#[derive(Debug, Copy, Clone)]
pub struct Options {
    /// Sets the minimum number of domain segments that must exist to parse successfully.
    ///
    /// ```rust
    /// use laks_common::email_address::*;
    ///
    /// assert!(
    ///     EmailAddress::parse_with_options(
    ///         "simon@localhost",
    ///         Options::default().with_no_minimum_sub_domains(),
    ///     ).is_ok()
    /// );
    /// assert_eq!(
    ///     EmailAddress::parse_with_options(
    ///         "simon@localhost",
    ///         Options::default().with_required_tld()
    ///     ),
    ///     Err(Error::DomainTooFew)
    /// );
    /// ```
    ///
    pub minimum_sub_domains: usize,

    /// Specifies if domain literals are allowed. Defaults to `true`.
    ///
    /// ```rust
    /// use laks_common::email_address::*;
    ///
    /// assert!(
    ///     EmailAddress::parse_with_options(
    ///         "email@[127.0.0.256]",
    ///         Options::default().with_domain_literal()
    ///     ).is_ok()
    /// );
    ///
    /// assert_eq!(
    ///     EmailAddress::parse_with_options(
    ///         "email@[127.0.0.256]",
    ///         Options::default().without_domain_literal()
    ///     ),
    ///     Err(Error::UnsupportedDomainLiteral),
    /// );
    /// ```
    ///
    pub allow_domain_literal: bool,

    /// Specified whether display text is allowed. Defaults to `true`. If you want strict
    /// email-only checking setting this to `false` will remove support for the prefix string
    /// and therefore the '<' and '>' brackets around the email part.
    ///
    /// ```rust
    /// use laks_common::email_address::*;
    ///
    /// assert_eq!(
    ///     EmailAddress::parse_with_options(
    ///         "Simon <simon@example.com>",
    ///         Options::default().without_display_text()
    ///     ),
    ///     Err(Error::UnsupportedDisplayName),
    /// );
    ///
    /// assert_eq!(
    ///     EmailAddress::parse_with_options(
    ///         "<simon@example.com>",
    ///         Options::default().without_display_text()
    ///     ),
    ///     Err(Error::InvalidCharacter),
    /// );
    /// ```
    ///
    pub allow_display_text: bool,

    /// Enable this to allow local parts which exceed the RFC's value to be accepted.
    ///
    /// ```rust
    /// use laks_common::email_address::*;
    /// let email = "reply+2a907e&3uofr1&&99cd5c22c2ca5b23655799316a8d8eb2dd83c3c487612cb9b9a00bf13f13afe2@mg1.substack.com";
    ///
    /// assert_eq!(
    ///     EmailAddress::parse_with_options(
    ///         email,
    ///         Options::default()
    ///     ),
    ///     Err(Error::LocalPartTooLong),
    /// );
    ///
    /// assert!(
    ///     EmailAddress::parse_with_options(
    ///         email,
    ///         Options::default().with_long_local_parts()
    ///     ).is_ok()
    /// );
    ///
    /// ```
    ///
    pub allow_long_local_parts: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            minimum_sub_domains: Default::default(),
            allow_domain_literal: true,
            allow_display_text: true,
            allow_long_local_parts: false,
        }
    }
}

impl Options {
    /// Set the value of `minimum_sub_domains`.
    #[inline(always)]
    pub const fn with_minimum_sub_domains(self, min: usize) -> Self {
        Self {
            minimum_sub_domains: min,
            ..self
        }
    }
    #[inline(always)]
    /// Set the value of `minimum_sub_domains` to zero.
    pub const fn with_no_minimum_sub_domains(self) -> Self {
        Self {
            minimum_sub_domains: 0,
            ..self
        }
    }
    #[inline(always)]
    /// Set the value of `minimum_sub_domains` to two, this has the effect of requiring a
    /// domain name with a top-level domain (TLD).
    pub const fn with_required_tld(self) -> Self {
        Self {
            minimum_sub_domains: 2,
            ..self
        }
    }
    /// Set the value of `allow_domain_literal` to `true`.
    #[inline(always)]
    pub const fn with_domain_literal(self) -> Self {
        Self {
            allow_domain_literal: true,
            ..self
        }
    }
    /// Set the value of `allow_domain_literal` to `false`.
    #[inline(always)]
    pub const fn without_domain_literal(self) -> Self {
        Self {
            allow_domain_literal: false,
            ..self
        }
    }
    /// Set the value of `allow_display_text` to `true`.
    #[inline(always)]
    pub const fn with_display_text(self) -> Self {
        Self {
            allow_display_text: true,
            ..self
        }
    }
    /// Set the value of `allow_display_text` to `false`.
    #[inline(always)]
    pub const fn without_display_text(self) -> Self {
        Self {
            allow_display_text: false,
            ..self
        }
    }

    /// Set the value of `allow_large_local_parts` to `true`.
    #[inline(always)]
    pub const fn with_long_local_parts(self) -> Self {
        Self {
            allow_long_local_parts: true,
            ..self
        }
    }
}
