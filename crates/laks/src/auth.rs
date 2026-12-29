use std::sync::Arc;

use axum::{extract::FromRequestParts, http::StatusCode};
use laks_appstate::AppState;
use laks_db::{
    error::DatabaseError,
    users::{Session, User},
};
use tower_cookies::Cookies;
use uuid::Uuid;

pub struct AuthUser {
    pub user_id: Uuid,
    pub user: User,
    pub session: Session,
}

impl FromRequestParts<Arc<AppState>> for AuthUser {
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &Arc<AppState>,
    ) -> Result<Self, Self::Rejection> {
        let token = Cookies::from_request_parts(parts, state)
            .await
            .ok()
            .and_then(|cookies| {
                cookies
                    .get("auth_token")
                    .map(|cookie| cookie.value().to_owned())
            })
            .or_else(|| {
                parts
                    .headers
                    .get("authorization")
                    .and_then(|value| value.to_str().ok())
                    .and_then(|authorization| authorization.strip_prefix("Bearer "))
                    .map(str::to_owned)
            })
            .ok_or(StatusCode::UNAUTHORIZED)?;

        let session = state
            .database
            .get_session_by_token(&token)
            .await
            .map_err(|error| {
                tracing::error!(%error, "Failed to fetch authenticated session");
                StatusCode::INTERNAL_SERVER_ERROR
            })?
            .ok_or(StatusCode::UNAUTHORIZED)?;

        let user =
            state
                .database
                .get_user(&session.user_id)
                .await
                .map_err(|error| match error {
                    DatabaseError::NotFound => StatusCode::UNAUTHORIZED,
                    error => {
                        tracing::error!(%error, "Failed to fetch authenticated user");
                        StatusCode::INTERNAL_SERVER_ERROR
                    }
                })?;

        parts.extensions.insert(user.clone());
        parts.extensions.insert(session.clone());

        Ok(Self {
            user_id: user.id.clone(),
            user,
            session,
        })
    }
}
