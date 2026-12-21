use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Duration, Utc};
use laks_appstate::AppState;
use laks_common::NormalizedName;
use laks_db::tokens::ApiToken;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};
use uuid::Uuid;

use crate::auth::AuthUser;

const VALID_SCOPES: [&str; 2] = ["packages:read", "packages:publish"];

pub fn create_routes() -> OpenApiRouter<Arc<AppState>> {
    OpenApiRouter::new()
        .routes(routes!(list_tokens, create_token))
        .routes(routes!(delete_token))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
struct CreateTokenRequest {
    name: String,
    expires_in_days: Option<i64>,
    scopes: Vec<String>,
    allowed_packages: Option<Vec<String>>,
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct TokenResponse {
    id: Uuid,
    name: String,
    token_prefix: String,
    scopes: Vec<String>,
    allowed_packages: Option<Vec<String>>,
    expires_at: Option<DateTime<Utc>>,
    last_used_at: Option<DateTime<Utc>>,
    created_at: DateTime<Utc>,
}

impl From<ApiToken> for TokenResponse {
    fn from(token: ApiToken) -> Self {
        Self {
            id: token.id,
            name: token.name,
            token_prefix: token.token_prefix,
            scopes: token.scopes.0,
            allowed_packages: token.allowed_packages.map(|packages| packages.0),
            expires_at: token.expires_at,
            last_used_at: token.last_used_at,
            created_at: token.created_at,
        }
    }
}

#[derive(Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
struct CreatedTokenResponse {
    #[serde(flatten)]
    metadata: TokenResponse,
    token: String,
}

#[utoipa::path(
    get,
    path = "/",
    tag = "tokens",
    responses(
        (status = 200, description = "Tokens owned by the authenticated user", body = [TokenResponse]),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
async fn list_tokens(
    AuthUser { user_id, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<TokenResponse>>, StatusCode> {
    laks_db::tokens::list_by_user(&state.pool, &user_id)
        .await
        .map(|tokens| Json(tokens.into_iter().map(TokenResponse::from).collect()))
        .map_err(|error| {
            tracing::error!(%error, "Failed to list API tokens");
            StatusCode::INTERNAL_SERVER_ERROR
        })
}

#[utoipa::path(
    post,
    path = "/",
    tag = "tokens",
    request_body = CreateTokenRequest,
    responses(
        (status = 201, description = "Token created; raw value is returned only once", body = CreatedTokenResponse),
        (status = 400, description = "Invalid token options"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    )
)]
async fn create_token(
    AuthUser { user_id, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(request): Json<CreateTokenRequest>,
) -> Result<Response, StatusCode> {
    let name = request.name.trim();
    if name.is_empty() || name.len() > 100 {
        return Err(StatusCode::BAD_REQUEST);
    }
    if request.scopes.is_empty()
        || request
            .scopes
            .iter()
            .any(|scope| !VALID_SCOPES.contains(&scope.as_str()))
    {
        return Err(StatusCode::BAD_REQUEST);
    }

    let expires_at = match request.expires_in_days {
        None => None,
        Some(days @ (30 | 90 | 365)) => Some(
            Utc::now()
                .checked_add_signed(Duration::days(days))
                .ok_or(StatusCode::BAD_REQUEST)?,
        ),
        Some(_) => return Err(StatusCode::BAD_REQUEST),
    };

    let allowed_packages = request
        .allowed_packages
        .map(|packages| {
            packages
                .iter()
                .map(|package| {
                    NormalizedName::new(package)
                        .map(|name| name.as_str().to_owned())
                        .map_err(|_| StatusCode::BAD_REQUEST)
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .transpose()?;

    let mut random_bytes = [0_u8; 32];
    getrandom::fill(&mut random_bytes).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let token = format!("pypi_tok_{}", hex::encode(random_bytes));
    let token_hash = hex::encode(Sha256::digest(token.as_bytes()));
    let token_prefix = token
        .get(..12)
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?
        .to_owned();

    let record = laks_db::tokens::create(
        &state.pool,
        laks_db::tokens::CreateToken {
            user_id: &user_id,
            name,
            token_prefix: &token_prefix,
            token_hash: &token_hash,
            scopes: request.scopes,
            allowed_packages,
            expires_at,
        },
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, "Failed to create API token");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    Ok((
        StatusCode::CREATED,
        Json(CreatedTokenResponse {
            metadata: TokenResponse::from(record),
            token,
        }),
    )
        .into_response())
}

#[utoipa::path(
    delete,
    path = "/{id}",
    tag = "tokens",
    params(("id" = Uuid, Path, description = "Token ID")),
    responses(
        (status = 204, description = "Token revoked"),
        (status = 401, description = "Unauthorized"),
        (status = 404, description = "Token not found"),
        (status = 500, description = "Internal server error")
    )
)]
async fn delete_token(
    AuthUser { user_id, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<StatusCode, StatusCode> {
    match laks_db::tokens::delete_by_user(&state.pool, &id, &user_id).await {
        Ok(true) => Ok(StatusCode::NO_CONTENT),
        Ok(false) => Err(StatusCode::NOT_FOUND),
        Err(error) => {
            tracing::error!(%error, %id, "Failed to revoke API token");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}
