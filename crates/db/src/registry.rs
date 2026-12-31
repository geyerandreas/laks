use laks_common::Version;
use laks_domain::NormalizedName;
use sea_orm::FromQueryResult;
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct Package {
    pub id: i32,
    pub name: String,
    pub normalized_name: NormalizedName,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, FromQueryResult)]
pub struct PackageSummary {
    pub name: String,
    pub latest_version: Option<String>,
    pub uploaded_at: Option<String>,
    pub total_downloads: i64,
}

#[derive(Debug, FromQueryResult)]
pub struct Release {
    pub id: i32,
    pub package_id: i32,
    pub release_version: String,
    pub summary: Option<String>,
    pub description_text: Option<String>,
    pub description_content_type: Option<String>,
    pub author: Option<String>,
    pub author_email: Option<String>,
    pub license: Option<String>,
    pub requires_python: Option<String>,
    pub is_yanked: bool,
    pub yanked_reason: Option<String>,
    pub created_at: String,
}

#[derive(Debug, FromQueryResult)]
pub struct PackageFile {
    pub id: i32,
    pub release_id: i32,
    pub filename: String,
    pub package_type: String,
    pub python_version: String,
    pub abi_tag: Option<String>,
    pub platform_tag: Option<String>,
    pub size_bytes: i64,
    pub sha256_digest: String,
    pub sha256_hash: String,
    pub md5_digest: Option<String>,
    pub storage_path: String,
    pub file_path: String,
    pub has_metadata: bool,
    pub metadata_sha256: Option<String>,
    pub uploaded_at: String,
    pub requires_python: Option<String>,
}

#[derive(Debug, FromQueryResult)]
pub struct RegistryFile {
    pub id: i32,
    pub release_id: i32,
    pub filename: String,
    pub package_type: String,
    pub python_version: String,
    pub abi_tag: Option<String>,
    pub platform_tag: Option<String>,
    pub size_bytes: i64,
    pub sha256_digest: String,
    pub md5_digest: Option<String>,
    pub storage_path: String,
    pub has_metadata: bool,
    pub metadata_sha256: Option<String>,
    pub uploaded_at: String,
    pub requires_python: Option<String>,
    pub release_version: String,
    pub is_yanked: bool,
    pub yanked_reason: Option<String>,
    pub summary: Option<String>,
    pub description_text: Option<String>,
    pub description_content_type: Option<String>,
    pub author: Option<String>,
    pub author_email: Option<String>,
    pub license: Option<String>,
}

impl PackageFile {
    pub fn sha256_hash(&self) -> &str {
        &self.sha256_digest
    }

    pub fn file_path(&self) -> &str {
        &self.storage_path
    }
}

pub struct NewRelease<'a> {
    pub package_id: i32,
    pub version: &'a Version,
    pub summary: Option<&'a str>,
    pub description_text: Option<&'a str>,
    pub description_content_type: Option<&'a str>,
    pub author: Option<&'a str>,
    pub author_email: Option<&'a str>,
    pub license: Option<&'a str>,
    pub requires_python: Option<&'a str>,
}

impl<'a> NewRelease<'a> {
    /// A release without any metadata.
    #[must_use]
    pub const fn new(package_id: i32, version: &'a Version) -> Self {
        Self {
            package_id,
            version,
            summary: None,
            description_text: None,
            description_content_type: None,
            author: None,
            author_email: None,
            license: None,
            requires_python: None,
        }
    }
}

pub struct NewReleaseFile<'a> {
    pub release_id: i32,
    pub filename: &'a str,
    pub package_type: &'a str,
    pub python_version: &'a str,
    pub abi_tag: Option<&'a str>,
    pub platform_tag: Option<&'a str>,
    pub size_bytes: i64,
    pub sha256_digest: &'a str,
    pub md5_digest: Option<&'a str>,
    pub storage_path: &'a str,
    pub has_metadata: bool,
    pub metadata_sha256: Option<&'a str>,
}
