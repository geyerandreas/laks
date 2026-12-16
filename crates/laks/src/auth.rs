use axum::{
    extract::{FromRef, FromRequestParts},
    http::StatusCode,
};
use laks_db::users::{Session, User};
use laks_settings::database::DbPool;
use tower_cookies::Cookies;
use uuid::Uuid;

pub struct AuthUser {
    pub user_id: Uuid,
    pub user: User,
    pub session: Session,
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    DbPool: FromRef<S>,
{
    type Rejection = StatusCode;

    async fn from_request_parts(
        parts: &mut axum::http::request::Parts,
        state: &S,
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

        let pool = DbPool::from_ref(state);
        let session = laks_db::users::get_session_by_token(&pool, &token)
            .await
            .map_err(|error| {
                tracing::error!(%error, "Failed to fetch authenticated session");
                StatusCode::INTERNAL_SERVER_ERROR
            })?
            .ok_or(StatusCode::UNAUTHORIZED)?;

        let user =
            laks_db::users::get(&pool, &session.user_id)
                .await
                .map_err(|error| match error {
                    sqlx::Error::RowNotFound => StatusCode::UNAUTHORIZED,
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
