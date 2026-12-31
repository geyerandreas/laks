use laks_domain::NormalizedName;
use laks_http::NormalizedPackageName;
use laks_http::ProjectName;
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

#[derive(Debug, Deserialize, ToSchema)]
pub struct RegisterPackageRequest {
    pub name: ProjectName,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct PackageResponse {
    pub name: NormalizedPackageName,
}

impl From<NormalizedName> for PackageResponse {
    fn from(name: NormalizedName) -> Self {
        Self { name: name.into() }
    }
}
