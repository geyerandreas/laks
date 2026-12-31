use std::borrow::Cow;

use laks_domain::{NormalizedName, NormalizedNameError};
use serde::{Deserialize, Serialize};
use utoipa::openapi::RefOr;
use utoipa::openapi::schema::{ObjectBuilder, Schema, SchemaType, Type};
use utoipa::{PartialSchema, ToSchema};

/// ECMA-262 compatible pattern for unnormalized PEP 503 input (uses `$` instead of `\z`).
const INPUT_OPENAPI_PATTERN: &str = r"^([A-Za-z0-9]|[A-Za-z0-9][A-Za-z0-9._-]*[A-Za-z0-9])$";

/// ECMA-262 compatible pattern for canonical PEP 503 output (lowercase, single `-` separators).
const CANONICAL_OPENAPI_PATTERN: &str = r"^[a-z0-9]+(?:-[a-z0-9]+)*$";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct ProjectName(String);

impl ProjectName {
    /// Consumes the value and returns its canonical name.
    pub fn into_inner(self) -> String {
        self.0
    }
}

impl PartialSchema for ProjectName {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(SchemaType::new(Type::String))
            .pattern(Some(INPUT_OPENAPI_PATTERN))
            .into()
    }
}

impl ToSchema for ProjectName {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("ProjectName")
    }
}

impl TryFrom<ProjectName> for NormalizedName {
    type Error = NormalizedNameError;

    fn try_from(input: ProjectName) -> Result<Self, Self::Error> {
        input.0.parse()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct NormalizedPackageName(String);

impl PartialSchema for NormalizedPackageName {
    fn schema() -> RefOr<Schema> {
        ObjectBuilder::new()
            .schema_type(SchemaType::new(Type::String))
            .pattern(Some(CANONICAL_OPENAPI_PATTERN))
            .into()
    }
}

impl ToSchema for NormalizedPackageName {
    fn name() -> Cow<'static, str> {
        Cow::Borrowed("NormalizedPackageName")
    }
}

impl From<NormalizedName> for NormalizedPackageName {
    fn from(name: NormalizedName) -> Self {
        Self(name.as_str().to_owned())
    }
}
