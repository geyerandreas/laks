use axum::{
    Json,
    extract::{Multipart, OriginalUri, Path, State},
    http::{StatusCode, header},
    response::{Html, IntoResponse, Response},
};
use laks_appstate::AppState;
use laks_common::NormalizedName;
use laks_db::registry::Package;
use laks_storage::{
    file::FileStorage,
    pkginfo::{Distribution, Metadata},
};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::{
    registry::{LAKS_JSON_MIME, ResponseFormat, SIMPLE_JSON_MIME},
    routes::error::{ProblemDetails, RegistryError},
    token_auth::PyPiTokenAuth,
};

/// Creates the registry routes
pub fn create_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(get_project))
        .routes(routes!(list_projects, upload_package))
}

#[derive(Serialize, ToSchema)]
pub struct ProjectListJson {
    pub meta: VersionMeta,
    pub projects: Vec<ProjectItem>,
}

impl ProjectListJson {
    fn from_projects(projects: Vec<String>) -> Self {
        Self {
            meta: VersionMeta {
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
            html.push_str(&format!(
                "<a href=\"{}{}/\">{}</a>\n",
                original_uri.path(),
                project,
                project
            ));
        }
        html.push_str("</body></html>");
        (
            StatusCode::OK,
            [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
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
            [(header::CONTENT_TYPE, SIMPLE_JSON_MIME)],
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
            [(header::CONTENT_TYPE, LAKS_JSON_MIME)],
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
}

impl PackageFileJson {
    fn from_package_file(value: laks_db::registry::PackageFile, package_name: &str) -> Self {
        let filename = value.filename;
        Self {
            url: format!("/packages/{package_name}/{filename}"),
            filename,
            hashes: HashMap::from([("sha256".to_owned(), value.sha256_digest.clone())]),
            requires_python: value.requires_python,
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
    path = "/simple/{project}/",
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
    Path(project): Path<String>,
    format: ResponseFormat,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, RegistryError> {
    let normalized = NormalizedName::new(&project)
        .map_err(|_| RegistryError::InvalidProjectName(project.clone()))?;

    let package = laks_db::registry::get_package(&state.pool, &normalized).await?;
    let files = laks_db::registry::get_package_files(&state.pool, package.id).await?;

    match format {
        ResponseFormat::Html => Ok(project_html_response(&normalized, files)),
        ResponseFormat::Json => Ok(project_simple_json_response(&normalized, files)),
        ResponseFormat::LaksJson => {
            Ok(project_laks_json_response(&normalized, &state.storage, files).await?)
        }
    }
}

fn project_html_response(normalized: &str, files: Vec<laks_db::registry::PackageFile>) -> Response {
    let links = files
        .into_iter()
        .map(|file| {
            let url = format!("/packages/{normalized}/{}", file.filename);
            let hash = file.sha256_digest;
            let requires_python = file
                .requires_python
                .map(|value| format!(r#" data-requires-python="{value}""#))
                .unwrap_or_default();
            format!(
                r#"<a href="{url}#sha256={hash}"{requires_python}>{}</a>"#,
                file.filename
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
    .replace("\n", "");
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        html_content,
    )
        .into_response()
}

fn project_simple_json_response(
    normalized: &str,
    files: Vec<laks_db::registry::PackageFile>,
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
        [(header::CONTENT_TYPE, SIMPLE_JSON_MIME)],
        Json(response_json),
    )
        .into_response()
}

async fn project_laks_json_response(
    normalized: &str,
    storage: &FileStorage,
    package_files: Vec<laks_db::registry::PackageFile>,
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
        [(header::CONTENT_TYPE, LAKS_JSON_MIME)],
        Json(response_json),
    )
        .into_response())
}

/// List all projects
#[utoipa::path(
    get,
    path = "/simple/",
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
async fn list_projects(
    State(state): State<AppState>,
    format: ResponseFormat,
    original_uri: OriginalUri,
) -> Result<impl IntoResponse, RegistryError> {
    let response = match format {
        ResponseFormat::Json => {
            let projects = laks_db::registry::get_packages(&state.pool).await?;
            SimpleJsonProjectListResponse::render(projects, &original_uri)
        }
        ResponseFormat::Html => {
            let projects = laks_db::registry::get_packages(&state.pool).await?;
            HtmlProjectListResponse::render(projects, &original_uri)
        }
        ResponseFormat::LaksJson => {
            let projects = laks_db::registry::get_package_summaries(&state.pool).await?;
            LaksJsonProjectListResponse::render(projects)
        }
    };
    Ok(response)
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
}

/// Upload a package
#[utoipa::path(
    post,
    path = "/simple/upload",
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
    State(state): State<AppState>,
    mut multipart: Multipart,
) -> Result<(StatusCode, Json<Package>), (StatusCode, String)> {
    let mut file_bytes = Vec::new();
    let mut filename = String::new();
    let mut name = String::new();
    let mut version = String::new();
    let mut requires_python = None;

    // Consume multipart stream safely
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?
    {
        let field_name = field.name().unwrap_or("").to_string();

        match field_name.as_str() {
            "content" => {
                filename = field.file_name().unwrap_or("artifact.whl").to_string();
                file_bytes = field
                    .bytes()
                    .await
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?
                    .to_vec();
            }
            "name" => {
                name = field
                    .text()
                    .await
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?;
            }
            "version" => {
                version = field
                    .text()
                    .await
                    .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?;
            }
            "requires_python" => {
                requires_python = Some(
                    field
                        .text()
                        .await
                        .map_err(|_| (StatusCode::BAD_REQUEST, "Bad request".to_owned()))?,
                );
            }
            _ => {}
        }
    }

    if file_bytes.is_empty() || name.is_empty() || version.is_empty() {
        return Err((StatusCode::BAD_REQUEST, "Bad request".to_owned()));
    }

    let normalized_name = NormalizedName::new(&name)
        .map_err(|_| (StatusCode::BAD_REQUEST, "Invalid package name".to_owned()))?;
    if !auth.allows_package(normalized_name.as_str()) {
        return Err((
            StatusCode::FORBIDDEN,
            "Token is not authorized to publish this package".to_owned(),
        ));
    }

    // Compute cryptographic SHA256 integrity hash required by client tools

    let mut hasher = Sha256::new();
    hasher.update(&file_bytes);
    let hash_result = hex::encode(hasher.finalize());

    // Write metadata to state layer, stream bytes to backend local storage folder path
    // Production note: Store package metadata & files on target block paths or S3
    let storage_key = format!("{}/{filename}", &normalized_name);
    let size_bytes = i64::try_from(file_bytes.len()).unwrap_or(i64::MAX);
    state
        .storage
        .put(&storage_key, file_bytes)
        .await
        .map_err(|error| {
            tracing::error!(%error, key = %storage_key, "failed to store package");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to store package".to_owned(),
            )
        })?;

    let package = laks_db::registry::add_package(&state.pool, &name)
        .await
        .map_err(|error| {
            tracing::error!(%error, package = %name, "failed to add package");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Failed to add package".to_owned(),
            )
        })?;

    let release = laks_db::registry::add_release(
        &state.pool,
        package.id,
        &version,
        None,
        None,
        None,
        None,
        None,
        None,
        requires_python.as_deref(),
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, package = %name, "failed to add release");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to add release".to_owned(),
        )
    })?;

    laks_db::registry::add_release_file(
        &state.pool,
        release.id,
        &filename,
        "bdist_wheel",
        "py3",
        None,
        None,
        size_bytes,
        &hash_result,
        None,
        &storage_key,
        false,
        None,
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, package = %name, file = %filename, "failed to add package file");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Failed to add package file".to_owned(),
        )
    })?;

    Ok((StatusCode::CREATED, Json(package)))
}
