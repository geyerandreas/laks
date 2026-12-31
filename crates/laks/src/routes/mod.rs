use crate::openapi::ApiDoc;
use axum::{
    Router,
    extract::{Path, Request, State},
    http::{HeaderValue, Method, StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};
use laks_domain::NormalizedName;
use std::{path::Path as FilePath, sync::Arc};
use tower::ServiceExt;
use tower_cookies::CookieManagerLayer;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;
use utoipa::OpenApi;
use utoipa_axum::{router::OpenApiRouter, routes};
use utoipa_swagger_ui::SwaggerUi;

use crate::AppState;
mod error;
mod health;
mod identity;
mod registry;
mod settings;
mod tokens;
mod user;

pub fn create_router(state: Arc<AppState>) -> Router {
    let api_router: OpenApiRouter<Arc<AppState>> = OpenApiRouter::with_openapi(ApiDoc::openapi())
        .nest("/api/v1/health", health::create_routes())
        .nest("/api/v1/users", user::create_routes())
        .nest("/api/v1/identity", identity::create_routes())
        .nest("/api/v1/registry", registry::create_routes())
        .routes(routes!(registry::list_projects))
        .nest("/api/v1/tokens", tokens::create_routes())
        .nest("/api/v1/settings", settings::create_routes())
        .route("/packages/{project}/{filename}", get(download_package))
        .layer(CookieManagerLayer::new())
        .layer(TraceLayer::new_for_http())
        .layer(
            CorsLayer::new()
                .allow_origin([
                    HeaderValue::from_static("http://localhost:3000"),
                    HeaderValue::from_static("http://127.0.0.1:3000"),
                ])
                .allow_methods([
                    axum::http::Method::POST,
                    axum::http::Method::GET,
                    axum::http::Method::PATCH,
                    axum::http::Method::DELETE,
                ])
                .allow_headers([
                    axum::http::header::CONTENT_TYPE,
                    axum::http::header::AUTHORIZATION,
                ])
                .allow_credentials(true),
        );

    let (router, mut api): (Router<Arc<AppState>>, _) = api_router.split_for_parts();
    if let Some(token_operations) = api.paths.paths.get("/api/v1/tokens").cloned() {
        api.paths
            .paths
            .insert("/api/v1/tokens/".to_owned(), token_operations);
    }

    let router = router
        // Serve Swagger UI at /api/docs with OpenAPI spec at /api/openapi.json
        .merge(SwaggerUi::new("/api/docs").url("/api/openapi.json", api))
        .fallback(serve_ui);

    router.with_state(state)
}

async fn serve_ui(request: Request) -> Response {
    serve_ui_from(request, FilePath::new("ui/dist")).await
}

async fn serve_ui_from(request: Request, directory: &FilePath) -> Response {
    let path = request.uri().path();
    if path == "/api"
        || path.starts_with("/api/")
        || (path.starts_with("/packages/") && path != "/packages/")
        || (request.method() != Method::GET && request.method() != Method::HEAD)
    {
        return StatusCode::NOT_FOUND.into_response();
    }

    let is_asset = path == "/assets"
        || path.starts_with("/assets/")
        || FilePath::new(path).extension().is_some();
    let files = ServeDir::new(directory);
    if is_asset {
        files.oneshot(request).await
    } else {
        files
            .fallback(ServeFile::new(directory.join("index.html")))
            .oneshot(request)
            .await
    }
    .unwrap_or_else(|error| match error {})
    .into_response()
}

async fn download_package(
    Path((project, filename)): Path<(String, String)>,
    State(state): State<Arc<AppState>>,
) -> Response {
    if filename.is_empty() || filename.contains('/') {
        return StatusCode::BAD_REQUEST.into_response();
    }

    let Ok(project) = NormalizedName::new(&project) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let core_metadata = filename.ends_with(".metadata");
    let key = format!("{}/{filename}", project.as_str());
    let Ok(data) = state.storage.get(&key).await else {
        return StatusCode::NOT_FOUND.into_response();
    };

    let mut response = data.into_response();
    response.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(if core_metadata {
            "text/plain; charset=utf-8"
        } else {
            "application/octet-stream"
        }),
    );
    response
}
