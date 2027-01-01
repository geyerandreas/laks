use axum::{
    Json,
    body::Body,
    extract::{Multipart, OriginalUri, Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use blake2::{Blake2b, digest::consts::U32};
use laks_appstate::AppState;
use laks_common::Version;
use laks_db::{
    error::ProjectDatabaseError,
    registry::{NewRelease, NewReleaseFile, Package},
};
use laks_domain::NormalizedName;
use laks_http::{ProblemDetails, ProjectName};
use laks_storage::{
    file::FileStorage,
    pkginfo::{Distribution, Metadata},
};
use md5::Md5;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::HashMap, fmt::Write as _, sync::Arc};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    auth::AuthUser,
    registry::{LAKS_JSON_MIME, ResponseFormat, SIMPLE_JSON_MIME},
    routes::error::RegistryError,
    token_auth::PyPiTokenAuth,
};

/// Creates the registry routes
pub fn create_routes() -> OpenApiRouter<Arc<AppState>> {
    OpenApiRouter::new()
        .routes(routes!(get_project))
        .routes(routes!(upload_package))
        .routes(routes!(legacy_upload))
        .routes(routes!(yank_release))
        .routes(routes!(delete_release))
        .routes(routes!(get_project_json))
        .routes(routes!(get_release_json))
}

#[derive(Serialize, ToSchema)]
pub struct ProjectListJson {
    pub meta: SimpleApiMeta,
    pub projects: Vec<ProjectItem>,
}

impl ProjectListJson {
    fn from_projects(projects: Vec<String>) -> Self {
        Self {
            meta: SimpleApiMeta {
                version: "1.0".to_owned(),
            },
            projects: projects
                .into_iter()
                .map(|name| ProjectItem { name })
                .collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct VersionMeta {
    #[serde(rename = "_version")]
    pub version: String,
}

#[derive(Serialize, ToSchema)]
pub struct SimpleApiMeta {
    #[serde(rename = "api-version")]
    pub version: String,
}

#[derive(Serialize, ToSchema)]
pub struct ProjectItem {
    pub name: String,
}

#[derive(Serialize, ToSchema)]
pub struct LaksProjectListJson {
    pub meta: VersionMeta,
    pub projects: Vec<LaksProjectItem>,
}

impl LaksProjectListJson {
    fn from_projects(projects: Vec<laks_db::registry::PackageSummary>) -> Self {
        Self {
            meta: VersionMeta {
                version: "1.0".to_owned(),
            },
            projects: projects
                .into_iter()
                .map(|project| LaksProjectItem {
                    name: project.name,
                    latest_version: project.latest_version,
                    uploaded_at: project.uploaded_at,
                    total_downloads: project.total_downloads,
                })
                .collect(),
        }
    }
}

#[derive(Serialize, ToSchema)]
pub struct LaksProjectItem {
    pub name: String,
    pub latest_version: Option<String>,
    pub uploaded_at: Option<String>,
    pub total_downloads: i64,
}

trait ProjectListResponse {
    fn render(projects: Vec<String>, original_uri: &OriginalUri) -> Response;
}

struct HtmlProjectListResponse;

impl ProjectListResponse for HtmlProjectListResponse {
    fn render(projects: Vec<String>, original_uri: &OriginalUri) -> Response {
        let mut html = String::from("<!DOCTYPE html><html><body>\n");
        for project in projects {
            if let Ok(normalized) = NormalizedName::new(&project) {
                let _ = writeln!(
                    html,
                    "<a href=\"{}{}/\">{}</a>",
                    original_uri.path(),
                    encode_path_segment(normalized.as_str()),
                    escape_html(normalized.as_str())
                );
            }
        }
        html.push_str("</body></html>");
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::VARY, "Accept"),
            ],
            Html(html),
        )
            .into_response()
    }
}

struct SimpleJsonProjectListResponse;

impl ProjectListResponse for SimpleJsonProjectListResponse {
    fn render(projects: Vec<String>, _: &OriginalUri) -> Response {
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, SIMPLE_JSON_MIME),
                (header::VARY, "Accept"),
            ],
            Json(ProjectListJson::from_projects(projects)),
        )
            .into_response()
    }
}

struct LaksJsonProjectListResponse;

impl LaksJsonProjectListResponse {
    fn render(projects: Vec<laks_db::registry::PackageSummary>) -> Response {
        (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, LAKS_JSON_MIME),
                (header::VARY, "Accept"),
            ],
            Json(LaksProjectListJson::from_projects(projects)),
        )
            .into_response()
    }
}

#[derive(Serialize, ToSchema)]
struct Meta {
    #[serde(rename = "api-version")]
    api_version: String,
}

#[derive(Serialize, ToSchema)]
struct PackageFileJson {
    filename: String,
    url: String,
    hashes: std::collections::HashMap<String, String>,
    #[serde(rename = "requires-python", skip_serializing_if = "Option::is_none")]
    requires_python: Option<String>,
    #[serde(rename = "core-metadata", skip_serializing_if = "Option::is_none")]
    core_metadata: Option<HashMap<String, String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[schema(schema_with = yanked_schema)]
    yanked: Option<Value>,
}

/// PEP 691's `yanked` field is `false` or a non-empty reason string
/// (`boolean | string`). `Option<Value>`'s default `ToSchema` derive emits
/// an untyped "any" schema, which utoipa's own `OpenApi` model cannot parse
/// back (see `openapi_document_is_structurally_valid` in
/// `crates/laks/tests/openapi_contract.rs`), so this provides an explicit,
/// round-trippable `oneOf` schema instead.
fn yanked_schema() -> utoipa::openapi::RefOr<utoipa::openapi::Schema> {
    use utoipa::openapi::schema::{ObjectBuilder, OneOfBuilder, Type};

    OneOfBuilder::new()
        .item(ObjectBuilder::new().schema_type(Type::Boolean))
        .item(ObjectBuilder::new().schema_type(Type::String))
        .into()
}

impl PackageFileJson {
    fn from_package_file(value: laks_db::registry::RegistryFile, package_name: &str) -> Self {
        let filename = value.filename;
        let mut hashes = HashMap::from([("sha256".to_owned(), value.sha256_digest.clone())]);
        if let Some(md5) = &value.md5_digest {
            hashes.insert("md5".to_owned(), md5.clone());
        }
        let core_metadata = value
            .metadata_sha256
            .map(|digest| HashMap::from([("sha256".to_owned(), digest)]));
        let yanked = value.is_yanked.then(|| {
            value
                .yanked_reason
                .map_or_else(|| json!(true), |reason| json!(reason))
        });
        Self {
            url: format!(
                "/packages/{package_name}/{}",
                encode_path_segment(&filename)
            ),
            filename,
            hashes,
            requires_python: value.requires_python,
            core_metadata,
            yanked,
        }
    }
}

#[derive(serde::Serialize, ToSchema)]
struct ProjectDetailsJson {
    meta: Meta,
    files: Vec<PackageFileJson>,
}

#[derive(serde::Serialize, ToSchema)]
struct ProjectDetailsLaksJson {
    project_name: String,
    files: Vec<ProjectDetailsLaksFileJson>,
}

#[derive(serde::Serialize, ToSchema)]
struct ProjectDetailsLaksFileJson {
    filename: String,
    #[schema(value_type = Object)]
    metadata: Metadata,
}

#[utoipa::path(
    get,
    path = "/{project}/",
    tag = "registry",
    responses(
        (
            status = 200,
            description = "HTML or JSON Index of the Packages",
            content(
                (String = "text/html"),
                (ProjectDetailsJson = SIMPLE_JSON_MIME),
                (ProjectDetailsLaksJson = LAKS_JSON_MIME),
            )
        ),
        (
            status = 400,
            description = "Invalid request",
            body = ProblemDetails
        ),
        (
            status = 404,
            description = "Project not found",
            body = ProblemDetails
        ),
        (
            status = 500,
            description = "Internal server error",
            body = ProblemDetails
        )
    )
)]
async fn get_project(
    Path(project): Path<ProjectName>,
    format: ResponseFormat,
    State(state): State<Arc<AppState>>,
) -> Result<impl IntoResponse, RegistryError> {
    let normalized = NormalizedName::try_from(project.clone())
        .map_err(|_| RegistryError::InvalidProjectName(project.clone().into_inner()))?;

    let package = match state.database.get_package(&normalized).await {
        Ok(package) => package,
        Err(ProjectDatabaseError::ProjectNotFound(_)) => {
            if !state.proxy {
                return Err(RegistryError::ProjectNotFound(project.into_inner()));
            }
            // Fall through to PyPI's package index rather than its browser project page.
            let (accept, fallback_content_type) = match format {
                ResponseFormat::Html => ("text/html", "text/html; charset=utf-8"),
                ResponseFormat::Json | ResponseFormat::LaksJson => {
                    (SIMPLE_JSON_MIME, SIMPLE_JSON_MIME)
                }
            };
            let pypi_url = format!("https://pypi.org/simple/{normalized}/");
            let response = match Client::new()
                .get(&pypi_url)
                .header(header::ACCEPT, accept)
                .send()
                .await
            {
                Ok(resp) if resp.status().is_success() => {
                    let content_type = resp
                        .headers()
                        .get(header::CONTENT_TYPE)
                        .cloned()
                        .unwrap_or_else(|| fallback_content_type.parse().unwrap());

                    let body = Body::from_stream(resp.bytes_stream());
                    Response::builder()
                        .status(StatusCode::OK)
                        .header(header::CONTENT_TYPE, content_type)
                        .header(header::VARY, "Accept")
                        .body(body)
                        .unwrap()
                }
                _ => StatusCode::NOT_FOUND.into_response(),
            };
            return Ok(response);
        }
        _ => {
            return Err(RegistryError::Internal(anyhow::Error::msg(
                "Failed to retrieve package",
            )));
        }
    };
    let files = state.database.get_package_files(package.id).await?;

    match format {
        ResponseFormat::Html => Ok(project_html_response(&normalized, files)),
        ResponseFormat::Json => Ok(project_simple_json_response(&normalized, files)),
        ResponseFormat::LaksJson => {
            Ok(project_laks_json_response(&normalized, &state.storage, files).await?)
        }
    }
}

fn project_html_response(
    normalized: &str,
    files: Vec<laks_db::registry::RegistryFile>,
) -> Response {
    let links = files
        .into_iter()
        .map(|file| {
            let url = format!(
                "/packages/{normalized}/{}",
                encode_path_segment(&file.filename)
            );
            let hash = file.sha256_digest;
            let requires_python = file.requires_python.map_or_default(|value| {
                format!(r#" data-requires-python="{}""#, escape_html(&value))
            });
            let yanked = if file.is_yanked {
                format!(
                    r#" data-yanked="{}""#,
                    escape_html(file.yanked_reason.as_deref().unwrap_or(""))
                )
            } else {
                String::new()
            };
            let core_metadata = file
                .metadata_sha256
                .map_or_default(|digest| format!(r#" data-core-metadata="sha256={digest}""#));
            format!(
                r#"<a href="{url}#sha256={hash}"{requires_python}{yanked}{core_metadata}>{}</a>"#,
                escape_html(&file.filename)
            )
        })
        .collect::<Vec<_>>()
        .join("\n");
    let html_content = format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
    <meta name="pypi:repository-version" content="1.0">
</head>
<body>
    <h1>Links for {normalized}</h1>
    {links}
</body>
</html>"#
    )
    .replace('\n', "");
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::VARY, "Accept"),
        ],
        html_content,
    )
        .into_response()
}

fn project_simple_json_response(
    normalized: &str,
    files: Vec<laks_db::registry::RegistryFile>,
) -> Response {
    let response_json = ProjectDetailsJson {
        meta: Meta {
            api_version: "1.0".to_owned(),
        },
        files: files
            .into_iter()
            .map(|file| PackageFileJson::from_package_file(file, normalized))
            .collect(),
    };
    (
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, SIMPLE_JSON_MIME),
            (header::VARY, "Accept"),
        ],
        Json(response_json),
    )
        .into_response()
}

async fn project_laks_json_response(
    normalized: &str,
    storage: &FileStorage,
    package_files: Vec<laks_db::registry::RegistryFile>,
) -> Result<Response, RegistryError> {
    let mut files = Vec::with_capacity(package_files.len());
    for package_file in package_files {
        let content = storage
            .get(&package_file.storage_path)
            .await
            .map_err(|error| RegistryError::Internal(anyhow::Error::new(error)))?;
        let distribution = Distribution::from_bytes(&package_file.filename, &content)
            .map_err(|error| RegistryError::Internal(anyhow::Error::new(error)))?;
        files.push(ProjectDetailsLaksFileJson {
            filename: package_file.filename,
            metadata: distribution.metadata().clone(),
        });
    }

    let response_json = ProjectDetailsLaksJson {
        project_name: normalized.to_owned(),
        files,
    };

    Ok((
        StatusCode::OK,
        [
            (header::CONTENT_TYPE, LAKS_JSON_MIME),
            (header::VARY, "Accept"),
        ],
        Json(response_json),
    )
        .into_response())
}

/// List all projects
#[utoipa::path(
    get,
    path = "/api/v1/registry/",
    tag = "registry",
    responses(
        (
            status = 200,
            description = "List of all projects",
            content(
                (String = "text/html"),
                (LaksProjectListJson = LAKS_JSON_MIME),
                (ProjectListJson = SIMPLE_JSON_MIME),
            )
        ),
        (
            status = 500,
            description = "Internal server error"
        ),
    ),
)]
pub async fn list_projects(
    State(state): State<Arc<AppState>>,
    format: ResponseFormat,
    original_uri: OriginalUri,
) -> Result<impl IntoResponse, RegistryError> {
    let response = match format {
        ResponseFormat::Json => {
            let projects = state
                .database
                .get_packages()
                .await?
                .into_iter()
                .filter_map(|project| NormalizedName::new(project).ok())
                .map(|project| project.as_str().to_owned())
                .collect();
            SimpleJsonProjectListResponse::render(projects, &original_uri)
        }
        ResponseFormat::Html => {
            let projects = state.database.get_packages().await?;
            HtmlProjectListResponse::render(projects, &original_uri)
        }
        ResponseFormat::LaksJson => {
            let projects = state.database.get_package_summaries().await?;
            LaksJsonProjectListResponse::render(projects)
        }
    };
    Ok(response)
}

#[utoipa::path(
    get,
    path = "/{project}/json",
    tag = "registry",
    params(("project" = String, Path, description = "Project name")),
    responses(
        (status = 200, description = "Warehouse-compatible project metadata"),
        (status = 404, description = "Project not found")
    )
)]
async fn get_project_json(
    Path(project): Path<String>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, RegistryError> {
    pypi_json(&state, &project, None).await
}

#[utoipa::path(
    get,
    path = "/{project}/{version}/json",
    tag = "registry",
    params(
        ("project" = String, Path, description = "Project name"),
        ("version" = String, Path, description = "Release version")
    ),
    responses(
        (status = 200, description = "Warehouse-compatible release metadata"),
        (status = 404, description = "Project or release not found")
    )
)]
async fn get_release_json(
    Path((project, version)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Value>, RegistryError> {
    pypi_json(&state, &project, Some(&version)).await
}

async fn pypi_json(
    state: &AppState,
    project: &str,
    requested_version: Option<&str>,
) -> Result<Json<Value>, RegistryError> {
    let normalized = NormalizedName::new(project)
        .map_err(|_| RegistryError::InvalidProjectName(project.to_owned()))?;
    let package = state.database.get_package(&normalized).await?;
    let all_files = state.database.get_package_files(package.id).await?;
    let files = all_files
        .into_iter()
        .filter(|file| requested_version.is_none_or(|version| file.release_version == version))
        .collect::<Vec<_>>();
    if files.is_empty() {
        return Err(RegistryError::ProjectNotFound(format!(
            "{}{}",
            normalized,
            requested_version.map_or_else(String::new, |version| format!(" {version}"))
        )));
    }

    let mut releases: HashMap<String, Vec<Value>> = HashMap::new();
    for file in &files {
        let has_signature = state
            .storage
            .exist(&format!("{}.asc", file.storage_path))
            .await
            .map_err(|error| RegistryError::Internal(anyhow::Error::new(error)))?;
        releases
            .entry(file.release_version.clone())
            .or_default()
            .push(pypi_file_json(file, normalized.as_str(), has_signature));
    }

    let selected_version = requested_version
        .or_else(|| files.first().map(|file| file.release_version.as_str()))
        .ok_or_else(|| RegistryError::ProjectNotFound(normalized.to_string()))?;
    let latest_file = files
        .iter()
        .find(|file| file.release_version == selected_version)
        .ok_or_else(|| RegistryError::ProjectNotFound(selected_version.to_owned()))?;
    let metadata = distribution_metadata(state, latest_file).await?;
    let info = warehouse_info(&metadata, &latest_file.release_version, latest_file);
    let urls = releases.get(selected_version).cloned().unwrap_or_default();

    Ok(Json(json!({
        "info": info,
        "last_serial": 0,
        "releases": releases,
        "urls": urls,
        "vulnerabilities": []
    })))
}

async fn distribution_metadata(
    state: &AppState,
    file: &laks_db::registry::RegistryFile,
) -> Result<Metadata, RegistryError> {
    let content = state
        .storage
        .get(&file.storage_path)
        .await
        .map_err(|error| RegistryError::Internal(anyhow::Error::new(error)))?;
    Distribution::from_bytes(&file.filename, &content)
        .map(|distribution| distribution.metadata().clone())
        .map_err(|error| RegistryError::Internal(anyhow::Error::new(error)))
}

fn warehouse_info(
    metadata: &Metadata,
    version: &str,
    file: &laks_db::registry::RegistryFile,
) -> Value {
    let project_urls = metadata
        .project_urls
        .iter()
        .flatten()
        .filter_map(|project_url| {
            let (label, url) = project_url.split_once(", ")?;
            Some((label.to_owned(), Value::String(url.to_owned())))
        })
        .collect::<serde_json::Map<String, Value>>();
    json!({
        "name": metadata.name,
        "version": version,
        "summary": metadata.summary.as_ref().or(file.summary.as_ref()),
        "description": metadata.description.as_ref().or(file.description_text.as_ref()),
        "description_content_type": metadata.description_content_type.as_ref().map(|d| d.as_str()).as_deref(),
        "author": metadata.author.as_ref().or(file.author.as_ref()),
        "author_email": metadata.author_email.as_ref().or(file.author_email.as_ref()),
        "maintainer": metadata.maintainer,
        "maintainer_email": metadata.maintainer_email,
        "license": metadata.license.as_ref().or(file.license.as_ref()),
        "license_expression": metadata.license_expression,
        "license_files": metadata.license_files,
        "classifiers": metadata.classifiers,
        "keywords": metadata.keywords.as_ref().map(|keywords| keywords.split(',').map(str::trim).collect::<Vec<_>>()),
        "home_page": metadata.home_page,
        "download_url": metadata.download_url,
        "project_urls": project_urls,
        "platform": metadata.platforms,
        "requires_python": metadata.requires_python.as_ref().or(file.requires_python.as_ref()),
        "requires_dist": metadata.requires_dist,
        "requires_external": metadata.requires_external,
        "provides_extra": metadata.provides_extras,
        "dynamic": metadata.dynamic,
        "yanked": file.is_yanked,
        "yanked_reason": file.yanked_reason
    })
}

fn pypi_file_json(
    file: &laks_db::registry::RegistryFile,
    project: &str,
    has_signature: bool,
) -> Value {
    let mut digests = serde_json::Map::new();
    digests.insert("sha256".to_owned(), json!(file.sha256_digest));
    if let Some(md5) = &file.md5_digest {
        digests.insert("md5".to_owned(), json!(md5));
    }
    json!({
        "filename": file.filename,
        "url": format!("/packages/{project}/{}", encode_path_segment(&file.filename)),
        "digests": digests,
        "packagetype": file.package_type,
        "python_version": file.python_version,
        "requires_python": file.requires_python,
        "size": file.size_bytes,
        "upload_time": file.uploaded_at,
        "upload_time_iso_8601": iso8601(&file.uploaded_at),
        "has_sig": has_signature,
        "gpg_sig": has_signature.then(|| format!(
            "/packages/{project}/{}.asc",
            encode_path_segment(&file.filename)
        )),
        "yanked": file.is_yanked,
        "yanked_reason": file.yanked_reason
    })
}

fn iso8601(value: &str) -> String {
    chrono::DateTime::parse_from_rfc3339(value)
        .map(|date| date.to_rfc3339())
        .or_else(|_| {
            chrono::NaiveDateTime::parse_from_str(value, "%Y-%m-%d %H:%M:%S")
                .map(|date| date.and_utc().to_rfc3339())
        })
        .unwrap_or_else(|_| value.to_owned())
}

fn encode_path_segment(value: &str) -> String {
    value
        .bytes()
        .map(|byte| {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
                char::from(byte).to_string()
            } else {
                format!("%{byte:02X}")
            }
        })
        .collect()
}

fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct YankReleaseRequest {
    yanked: bool,
    reason: Option<String>,
}

#[utoipa::path(
    patch,
    path = "/projects/{project}/releases/{version}",
    tag = "registry",
    params(
        ("project" = String, Path, description = "Project name"),
        ("version" = String, Path, description = "Release version")
    ),
    request_body = YankReleaseRequest,
    responses(
        (status = 204, description = "Release yanked or unyanked"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Administrator access required"),
        (status = 404, description = "Project or release not found")
    )
)]
async fn yank_release(
    AuthUser { user, .. }: AuthUser,
    Path((project, version)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
    Json(request): Json<YankReleaseRequest>,
) -> Result<StatusCode, StatusCode> {
    if !user.is_admin {
        return Err(StatusCode::FORBIDDEN);
    }
    let normalized = NormalizedName::new(&project).map_err(|_| StatusCode::BAD_REQUEST)?;
    let package = state
        .database
        .get_package(&normalized)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let updated = state
        .database
        .set_release_yanked(
            package.id,
            &version,
            request.yanked,
            request.reason.as_deref(),
        )
        .await
        .map_err(|error| {
            tracing::error!(%error, %project, %version, "Failed to update release yanked state");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    if updated {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

#[utoipa::path(
    delete,
    path = "/projects/{project}/releases/{version}",
    tag = "registry",
    params(
        ("project" = String, Path, description = "Project name"),
        ("version" = String, Path, description = "Release version")
    ),
    responses(
        (status = 204, description = "Release and its distribution files deleted"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Administrator access required"),
        (status = 404, description = "Project or release not found")
    )
)]
async fn delete_release(
    AuthUser { user, .. }: AuthUser,
    Path((project, version)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Result<StatusCode, StatusCode> {
    if !user.is_admin {
        return Err(StatusCode::FORBIDDEN);
    }
    let normalized = NormalizedName::new(&project).map_err(|_| StatusCode::BAD_REQUEST)?;
    let package = state
        .database
        .get_package(&normalized)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;
    let files = state
        .database
        .get_package_files(package.id)
        .await
        .map_err(|error| {
            tracing::error!(%error, %project, %version, "Failed to load release files");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    let release_files = files
        .into_iter()
        .filter(|file| file.release_version == version)
        .collect::<Vec<_>>();
    if release_files.is_empty() {
        return Err(StatusCode::NOT_FOUND);
    }
    for file in &release_files {
        delete_storage_file(&state.storage, &file.storage_path).await?;
        if file.has_metadata {
            let metadata_path = format!("{}.metadata", file.storage_path);
            delete_storage_file(&state.storage, &metadata_path).await?;
        }
        let signature_path = format!("{}.asc", file.storage_path);
        delete_storage_file(&state.storage, &signature_path).await?;
    }
    let deleted = state
        .database
        .delete_release(package.id, &version)
        .await
        .map_err(|error| {
            tracing::error!(%error, %project, %version, "Failed to delete release");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    if !deleted {
        return Err(StatusCode::NOT_FOUND);
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_storage_file(storage: &FileStorage, path: &str) -> Result<(), StatusCode> {
    let exists = storage.exist(path).await.map_err(|error| {
        tracing::error!(%error, %path, "Failed to check release artifact");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;
    if exists {
        storage.delete(path).await.map_err(|error| {
            tracing::error!(%error, %path, "Failed to delete release artifact");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    }
    Ok(())
}

#[derive(ToSchema)]
#[allow(dead_code)]
pub struct UploadPayload {
    /// The package archive to upload
    #[schema(value_type = String, format = Binary)]
    pub content: Vec<u8>,
    /// The package name
    pub name: String,
    /// The package version
    pub version: String,
    /// Requires python
    pub requires_python: Option<String>,
    /// Optional client-provided SHA256 checksum
    pub sha256_digest: Option<String>,
    /// Optional client-provided MD5 checksum
    pub md5_digest: Option<String>,
    /// Optional client-provided Blake2b-256 checksum
    pub blake2_256_digest: Option<String>,
    /// Optional ASCII-armored GPG signature
    pub gpg_signature: Option<String>,
}

/// Upload a package
#[utoipa::path(
    post,
    path = "/upload",
    tag = "registry",
    request_body(
        content = UploadPayload,
        description = "The package file and associated metadata",
        content_type = "multipart/form-data"
    ),
    responses(
        (status = 201, description = "Package upload successful"),
        (status = 400, description = "Bad request"),
    ),
)]
async fn upload_package(
    auth: PyPiTokenAuth,
    State(state): State<Arc<AppState>>,
    multipart: Multipart,
) -> Result<(StatusCode, Json<Package>), (StatusCode, String)> {
    let package = perform_upload(auth, state, multipart).await?;
    Ok((StatusCode::CREATED, Json(package)))
}

#[utoipa::path(
    post,
    path = "/legacy/",
    tag = "registry",
    request_body(
        content = UploadPayload,
        description = "Twine-compatible multipart distribution upload",
        content_type = "multipart/form-data"
    ),
    responses(
        (status = 200, description = "Distribution uploaded successfully"),
        (status = 400, description = "Invalid distribution or metadata"),
        (status = 401, description = "Authentication required"),
        (status = 403, description = "Token is not authorized to publish this project"),
        (status = 409, description = "Distribution already exists")
    )
)]
async fn legacy_upload(
    auth: PyPiTokenAuth,
    State(state): State<Arc<AppState>>,
    multipart: Multipart,
) -> Result<(StatusCode, &'static str), (StatusCode, String)> {
    perform_upload(auth, state, multipart).await?;
    Ok((StatusCode::OK, "OK\n"))
}

async fn perform_upload(
    auth: PyPiTokenAuth,
    state: Arc<AppState>,
    multipart: Multipart,
) -> Result<Package, (StatusCode, String)> {
    let parts = parse_upload(multipart).await?;
    let mut upload = validate_upload(&auth, parts)?;
    write_upload_files(&state.storage, &mut upload).await?;
    persist_upload(&state, &upload).await
}

struct UploadParts {
    file_bytes: Vec<u8>,
    filename: String,
    name: String,
    version: Option<Version>,
    sha256_digest: Option<String>,
    md5_digest: Option<String>,
    blake2_digest: Option<String>,
    gpg_signature: Option<Vec<u8>>,
}

struct ValidatedUpload {
    file_bytes: Vec<u8>,
    filename: String,
    normalized_name: NormalizedName,
    metadata: Metadata,
    metadata_bytes: Vec<u8>,
    sha256_digest: String,
    md5_digest: String,
    metadata_sha256: String,
    size_bytes: i64,
    package_type: String,
    python_version: String,
    has_signature: bool,
    gpg_signature: Option<Vec<u8>>,
}

async fn parse_upload(mut multipart: Multipart) -> Result<UploadParts, (StatusCode, String)> {
    let mut parts = UploadParts {
        file_bytes: Vec::new(),
        filename: String::new(),
        name: String::new(),
        version: None,
        sha256_digest: None,
        md5_digest: None,
        blake2_digest: None,
        gpg_signature: None,
    };
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?
    {
        let field_name = field.name().unwrap_or("").to_owned();
        match field_name.as_str() {
            "content" | "file" => {
                parts.filename = field.file_name().unwrap_or("").to_owned();
                parts.file_bytes = field
                    .bytes()
                    .await
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?
                    .to_vec();
            }
            "name" => {
                parts.name = field
                    .text()
                    .await
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?;
            }
            "version" => {
                let version = field
                    .text()
                    .await
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?;
                parts.version = if version.is_empty() {
                    None
                } else {
                    Some(Version::new(version).map_err(|_| {
                        (
                            StatusCode::BAD_REQUEST,
                            "Invalid package version".to_owned(),
                        )
                    })?)
                };
            }
            "sha256_digest" => {
                parts.sha256_digest = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?,
                );
            }
            "md5_digest" => {
                parts.md5_digest = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?,
                );
            }
            "blake2_256_digest" | "blake2b_256_digest" => {
                parts.blake2_digest = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?,
                );
            }
            "gpg_signature" => {
                parts.gpg_signature = Some(
                    field
                        .bytes()
                        .await
                        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?
                        .to_vec(),
                );
            }
            _ => {}
        }
    }
    Ok(parts)
}

fn validate_upload(
    auth: &PyPiTokenAuth,
    parts: UploadParts,
) -> Result<ValidatedUpload, (StatusCode, String)> {
    if parts.file_bytes.is_empty() || !is_safe_filename(&parts.filename) {
        return Err((StatusCode::BAD_REQUEST, "Bad request".to_owned()));
    }
    let distribution =
        Distribution::from_bytes(&parts.filename, &parts.file_bytes).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "Invalid distribution archive".to_owned(),
            )
        })?;
    let metadata_bytes =
        Distribution::core_metadata(&parts.filename, &parts.file_bytes).map_err(|_| {
            (
                StatusCode::BAD_REQUEST,
                "Invalid distribution metadata".to_owned(),
            )
        })?;
    let metadata = Metadata::parse(&metadata_bytes).map_err(|_| {
        (
            StatusCode::BAD_REQUEST,
            "Invalid distribution metadata".to_owned(),
        )
    })?;
    if (!parts.name.is_empty()
        && NormalizedName::new(&parts.name).ok().as_deref()
            != NormalizedName::new(&metadata.name).ok().as_deref())
        || parts
            .version
            .as_ref()
            .is_some_and(|version| version != &metadata.version)
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Submitted project metadata does not match the distribution".to_owned(),
        ));
    }
    let normalized_name = NormalizedName::new(&metadata.name)
        .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid package name".to_owned()))?;
    if !auth.allows_package(normalized_name.as_str()) {
        return Err((
            StatusCode::FORBIDDEN,
            "Token is not authorized to publish this package".to_owned(),
        ));
    }

    let sha256_digest = hex::encode(Sha256::digest(&parts.file_bytes));
    if parts
        .sha256_digest
        .as_deref()
        .is_some_and(|digest| !digest.eq_ignore_ascii_case(&sha256_digest))
    {
        return Err((StatusCode::BAD_REQUEST, "SHA256 digest mismatch".to_owned()));
    }
    let md5_digest = hex::encode(Md5::digest(&parts.file_bytes));
    if parts
        .md5_digest
        .as_deref()
        .is_some_and(|digest| !digest.eq_ignore_ascii_case(&md5_digest))
    {
        return Err((StatusCode::BAD_REQUEST, "MD5 digest mismatch".to_owned()));
    }
    let blake2_digest = hex::encode(Blake2b::<U32>::digest(&parts.file_bytes));
    if parts
        .blake2_digest
        .as_deref()
        .is_some_and(|digest| !digest.eq_ignore_ascii_case(&blake2_digest))
    {
        return Err((
            StatusCode::BAD_REQUEST,
            "Blake2b-256 digest mismatch".to_owned(),
        ));
    }
    Ok(ValidatedUpload {
        has_signature: parts.gpg_signature.is_some(),
        size_bytes: i64::try_from(parts.file_bytes.len()).unwrap_or(i64::MAX),
        metadata_sha256: hex::encode(Sha256::digest(&metadata_bytes)),
        package_type: distribution.r#type().to_string(),
        python_version: distribution.python_version().to_owned(),
        file_bytes: parts.file_bytes,
        filename: parts.filename,
        normalized_name,
        metadata,
        metadata_bytes,
        sha256_digest,
        md5_digest,
        gpg_signature: parts.gpg_signature,
    })
}

async fn write_upload_files(
    storage: &FileStorage,
    upload: &mut ValidatedUpload,
) -> Result<(), (StatusCode, String)> {
    let normalized_name = upload.normalized_name.as_str();
    let filename = &upload.filename;
    let artifact_key = format!("{normalized_name}/{filename}");
    let metadata_key = format!("{artifact_key}.metadata");
    let signature_key = format!("{artifact_key}.asc");
    storage
        .put(&artifact_key, std::mem::take(&mut upload.file_bytes))
        .await
        .map_err(|error| {
            tracing::error!(%error, key = %artifact_key, "failed to store package");
            (
                StatusCode::CONFLICT,
                "Distribution already exists".to_owned(),
            )
        })?;
    if let Err(error) = storage
        .put(&metadata_key, std::mem::take(&mut upload.metadata_bytes))
        .await
    {
        let _ = storage.delete(&artifact_key).await;
        tracing::error!(%error, key = %metadata_key, "failed to store package metadata");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to store package metadata".to_owned(),
        ));
    }
    if let Some(signature) = upload.gpg_signature.take()
        && let Err(error) = storage.put(&signature_key, signature).await
    {
        let _ = storage.delete(&artifact_key).await;
        let _ = storage.delete(&metadata_key).await;
        tracing::error!(%error, key = %signature_key, "failed to store GPG signature");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to store GPG signature".to_owned(),
        ));
    }
    Ok(())
}

async fn persist_upload(
    state: &AppState,
    upload: &ValidatedUpload,
) -> Result<Package, (StatusCode, String)> {
    let normalized_name = upload.normalized_name.as_str();
    let filename = &upload.filename;
    let storage_path = format!("{normalized_name}/{filename}");
    let package = match state.database.add_package(&upload.metadata.name).await {
        Ok(package) => package,
        Err(error) => {
            cleanup_upload_files(&state.storage, upload).await;
            tracing::error!(%error, package = %upload.metadata.name, "failed to add package");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to add package".to_owned(),
            ));
        }
    };
    let content_type = upload
        .metadata
        .description_content_type
        .as_ref()
        .map(|d| d.as_str());
    let release = match state
        .database
        .add_release(NewRelease {
            summary: upload.metadata.summary.as_deref(),
            description_text: upload.metadata.description.as_deref(),
            description_content_type: content_type.as_deref(),
            author: upload.metadata.author.as_deref(),
            author_email: upload.metadata.author_email.as_deref(),
            license: upload.metadata.license.as_deref(),
            requires_python: upload.metadata.requires_python.as_deref(),
            ..NewRelease::new(package.id, &upload.metadata.version)
        })
        .await
    {
        Ok(release) => release,
        Err(error) => {
            cleanup_upload_files(&state.storage, upload).await;
            tracing::error!(%error, package = %upload.metadata.name, "failed to add release");
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to add release".to_owned(),
            ));
        }
    };
    let file = state
        .database
        .add_release_file(NewReleaseFile {
            release_id: release.id,
            filename: &upload.filename,
            package_type: &upload.package_type,
            python_version: &upload.python_version,
            abi_tag: None,
            platform_tag: None,
            size_bytes: upload.size_bytes,
            sha256_digest: &upload.sha256_digest,
            md5_digest: Some(&upload.md5_digest),
            storage_path: &storage_path,
            has_metadata: true,
            metadata_sha256: Some(&upload.metadata_sha256),
        })
        .await;
    if let Err(error) = file {
        cleanup_upload_files(&state.storage, upload).await;
        tracing::error!(%error, package = %upload.metadata.name, file = %upload.filename, "failed to add package file");
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to add package file".to_owned(),
        ));
    }
    Ok(package)
}

async fn cleanup_upload_files(storage: &FileStorage, upload: &ValidatedUpload) {
    let normalized_name = upload.normalized_name.as_str();
    let filename = &upload.filename;
    let artifact_key = format!("{normalized_name}/{filename}");
    for key in [artifact_key.clone(), format!("{artifact_key}.metadata")] {
        if let Err(error) = storage.delete(&key).await {
            tracing::error!(%error, %key, "Failed to clean up incomplete upload");
        }
    }
    if upload.has_signature
        && let Err(error) = storage.delete(&format!("{artifact_key}.asc")).await
    {
        tracing::error!(%error, key = %artifact_key, "Failed to clean up incomplete GPG signature");
    }
}

fn is_safe_filename(filename: &str) -> bool {
    !filename.is_empty()
        && filename != "."
        && filename != ".."
        && filename
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'-' | b'_' | b'+'))
}
