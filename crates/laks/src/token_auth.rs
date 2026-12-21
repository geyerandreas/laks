use std::sync::Arc;

use axum::{
    extract::FromRequestParts,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use laks_appstate::AppState;
use laks_settings::database::DbPool;
use sha2::{Digest, Sha256};
use uuid::Uuid;

pub struct PyPiTokenAuth {
    allowed_packages: Option<Vec<String>>,
}

impl PyPiTokenAuth {
    pub fn allows_package(&self, package: &str) -> bool {
        self.allowed_packages
            .as_ref()
            .is_none_or(|packages| packages.iter().any(|allowed| allowed == package))
    }
}

impl FromRequestParts<Arc<AppState>> for PyPiTokenAuth {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|authorization| {
                let (scheme, encoded) = authorization.split_once(' ')?;
                scheme.eq_ignore_ascii_case("basic").then_some(encoded)
            })
            .and_then(|encoded| STANDARD.decode(encoded).ok())
            .and_then(|credentials| String::from_utf8(credentials).ok())
            .and_then(|credentials| {
                let (username, token) = credentials.split_once(':')?;
                (username == "__token__" && !token.is_empty()).then_some(token.to_owned())
            })
            .ok_or_else(unauthorized)?;

        let digest = hex::encode(Sha256::digest(token.as_bytes()));
        let pool = state.pool.clone();
        let token = laks_db::tokens::get_by_hash(&pool, &digest)
            .await
            .map_err(|error| {
                tracing::error!(%error, "Failed to fetch PyPI API token");
                StatusCode::INTERNAL_SERVER_ERROR.into_response()
            })?
            .ok_or_else(unauthorized)?;

        if !token
            .scopes
            .0
            .iter()
            .any(|scope| scope == "packages:publish")
        {
            return Err(StatusCode::FORBIDDEN.into_response());
        }

        let token_id = token.id;
        let auth = Self {
            allowed_packages: token.allowed_packages.map(|packages| packages.0),
        };
        mark_used(pool, token_id);

        Ok(auth)
    }
}

fn mark_used(pool: DbPool, token_id: Uuid) {
    tokio::spawn(async move {
        if let Err(error) = laks_db::tokens::touch(&pool, &token_id, chrono::Utc::now()).await {
            tracing::error!(%error, %token_id, "Failed to update PyPI API token last-used time");
        }
    });
}

fn unauthorized() -> Response {
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, "Basic realm=\"pypi\"")],
    )
        .into_response()
}
