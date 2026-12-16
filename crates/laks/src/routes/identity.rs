use axum::{Json, extract::State, http::StatusCode, response::IntoResponse};
use cookie::time::SignedDuration;
use laks_appstate::AppState;
use laks_auth::{jwt::JwtService, password::verify_password};
use laks_common::{email_address::EmailAddress, user_name::UserName};
use laks_settings::database::DbPool;
use serde::{Deserialize, Serialize};
use std::str::FromStr;
use tower_cookies::{Cookie, Cookies};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::auth::AuthUser;

const AUTH_COOKIE_NAME: &str = "auth_token";
const AUTH_COOKIE_MAX_AGE: SignedDuration = SignedDuration::hours(24);

/// Creates the identity routes.
pub fn create_routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(login))
        .routes(routes!(logout))
        .routes(routes!(me))
        .routes(routes!(register))
        .routes(routes!(change_password))
        .routes(routes!(verify_email))
        .routes(routes!(resend_verification))
        .routes(routes!(forgot_password))
        .routes(routes!(request_password_reset))
        .routes(routes!(reset_password))
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct LoginResponse {
    pub access_token: String,
    pub token_type: &'static str,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct Register {
    pub name: String,
    pub email: String,
    pub password: String,
}

#[derive(Debug, Serialize, ToSchema)]
struct RegisterResponse {
    pub email: EmailAddress,
    pub name: String,
}

#[derive(Debug, Serialize, ToSchema)]
struct IdentityResponse {
    pub email: EmailAddress,
    pub name: String,
}

impl From<laks_db::users::User> for RegisterResponse {
    fn from(user: laks_db::users::User) -> Self {
        Self {
            email: user.email,
            name: user.name.into_inner(),
        }
    }
}

impl From<laks_db::users::User> for IdentityResponse {
    fn from(user: laks_db::users::User) -> Self {
        Self {
            email: user.email,
            name: user.name.into_inner(),
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ChangePasswordRequest {
    pub current_password: String,
    pub new_password: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct EmailRequest {
    pub email: String,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct TokenRequest {
    pub token: String,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ResetPasswordRequest {
    pub token: String,
    pub new_password: String,
}

/// Login.
#[utoipa::path(
    post,
    path = "/login",
    tag = "identity",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Authorized", body = LoginResponse),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    ),
)]
pub async fn login(
    cookies: Cookies,
    State(pool): State<DbPool>,
    State(jwt): State<JwtService>,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, StatusCode> {
    let user = laks_db::users::get_auth_credentials_by_email(&pool, &payload.email)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to fetch login credentials");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if !verify_password(&payload.password, &user.password_hash) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let access_token = jwt
        .create_token_with_auth_version(
            user.id,
            user.auth_version,
            AUTH_COOKIE_MAX_AGE.whole_seconds(),
        )
        .map_err(|error| {
            tracing::error!(%error, "Failed to create authentication token");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    cookies.add(auth_cookie(&access_token, AUTH_COOKIE_MAX_AGE));

    Ok(Json(LoginResponse {
        access_token,
        token_type: "Bearer",
    }))
}

/// Logout and revoke all active sessions for the authenticated user.
#[utoipa::path(
    post,
    path = "/logout",
    tag = "identity",
    responses(
        (status = 200, description = "Logged out"),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    ),
)]
pub async fn logout(
    AuthUser { user_id }: AuthUser,
    State(pool): State<DbPool>,
    cookies: Cookies,
) -> Result<impl IntoResponse, StatusCode> {
    let revoked = laks_db::users::revoke_sessions(&pool, user_id)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to revoke authentication sessions");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    if !revoked {
        return Err(StatusCode::UNAUTHORIZED);
    }

    cookies.add(auth_cookie("", SignedDuration::ZERO));
    Ok(StatusCode::OK)
}

/// Returns the authenticated user's identity.
#[utoipa::path(
    get,
    path = "/me",
    tag = "identity",
    responses(
        (status = 200, description = "Current identity", body = IdentityResponse),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    ),
)]
async fn me(
    AuthUser { user_id }: AuthUser,
    State(pool): State<DbPool>,
) -> Result<Json<IdentityResponse>, StatusCode> {
    let user = laks_db::users::get(&pool, user_id)
        .await
        .map_err(|error| match error {
            sqlx::Error::RowNotFound => StatusCode::UNAUTHORIZED,
            error => {
                tracing::error!(%error, "Failed to fetch authenticated identity");
                StatusCode::INTERNAL_SERVER_ERROR
            }
        })?;

    Ok(Json(IdentityResponse::from(user)))
}

#[utoipa::path(
    post,
    path = "/verify-email",
    tag = "identity",
    request_body = TokenRequest,
    responses(
        (status = 501, description = "Email verification is not configured")
    ),
)]
async fn verify_email(Json(request): Json<TokenRequest>) -> StatusCode {
    drop(request.token);
    StatusCode::NOT_IMPLEMENTED
}

#[utoipa::path(
    post,
    path = "/resend-verification",
    tag = "identity",
    request_body = EmailRequest,
    responses(
        (status = 501, description = "Email verification is not configured")
    ),
)]
async fn resend_verification(Json(request): Json<EmailRequest>) -> StatusCode {
    drop(request.email);
    StatusCode::NOT_IMPLEMENTED
}

#[utoipa::path(
    post,
    path = "/forgot-password",
    tag = "identity",
    request_body = EmailRequest,
    responses(
        (status = 501, description = "Password reset email delivery is not configured")
    ),
)]
async fn forgot_password(Json(request): Json<EmailRequest>) -> StatusCode {
    drop(request.email);
    StatusCode::NOT_IMPLEMENTED
}

#[utoipa::path(
    post,
    path = "/request-password-reset",
    tag = "identity",
    request_body = EmailRequest,
    responses(
        (status = 501, description = "Password reset email delivery is not configured")
    ),
)]
async fn request_password_reset(Json(request): Json<EmailRequest>) -> StatusCode {
    drop(request.email);
    StatusCode::NOT_IMPLEMENTED
}

#[utoipa::path(
    post,
    path = "/reset-password",
    tag = "identity",
    request_body = ResetPasswordRequest,
    responses(
        (status = 501, description = "Password reset is not configured")
    ),
)]
async fn reset_password(Json(request): Json<ResetPasswordRequest>) -> StatusCode {
    drop((request.token, request.new_password));
    StatusCode::NOT_IMPLEMENTED
}

/// Register.
#[utoipa::path(
    post,
    path = "/register",
    tag = "identity",
    request_body = Register,
    responses(
        (status = 201, description = "User created successfully", body = RegisterResponse),
        (status = 400, description = "Invalid registration details"),
        (status = 409, description = "Email address is already in use"),
        (status = 500, description = "Internal server error")
    ),
)]
async fn register(
    State(pool): State<DbPool>,
    Json(payload): Json<Register>,
) -> Result<(StatusCode, Json<RegisterResponse>), StatusCode> {
    let name = UserName::new(payload.name).map_err(|_| StatusCode::BAD_REQUEST)?;
    let email = EmailAddress::from_str(&payload.email).map_err(|_| StatusCode::BAD_REQUEST)?;

    laks_db::users::create(
        &pool,
        &laks_db::users::UserCreate {
            is_admin: false,
            name,
            email,
            password: payload.password,
        },
    )
    .await
    .map(|user| (StatusCode::CREATED, Json(RegisterResponse::from(user))))
    .map_err(|error| match error {
        laks_db::error::DatabaseError::DatabaseError(sqlx::Error::Database(error))
            if error.is_unique_violation() =>
        {
            StatusCode::CONFLICT
        }
        error => {
            tracing::error!(%error, "Failed to register user");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    })
}

/// Change the authenticated user's password.
#[utoipa::path(
    post,
    path = "/change-password",
    tag = "identity",
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Password changed"),
        (status = 400, description = "New password must be at least 8 characters"),
        (status = 401, description = "Unauthorized or current password is incorrect"),
        (status = 500, description = "Internal server error")
    ),
)]
async fn change_password(
    AuthUser { user_id }: AuthUser,
    State(pool): State<DbPool>,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<StatusCode, StatusCode> {
    match crate::identity_service::change_password(
        &pool,
        user_id,
        &payload.current_password,
        &payload.new_password,
    )
    .await
    {
        Ok(()) => Ok(StatusCode::NO_CONTENT),
        Err(crate::identity_service::ChangePasswordError::InvalidCredentials) => {
            Err(StatusCode::UNAUTHORIZED)
        }
        Err(crate::identity_service::ChangePasswordError::InvalidPassword) => {
            Err(StatusCode::BAD_REQUEST)
        }
        Err(error) => {
            tracing::error!(%error, "Failed to change password");
            Err(StatusCode::INTERNAL_SERVER_ERROR)
        }
    }
}

fn auth_cookie(value: &str, max_age: SignedDuration) -> Cookie<'static> {
    Cookie::build((AUTH_COOKIE_NAME, value.to_owned()))
        .path("/")
        .max_age(max_age)
        .http_only(true)
        .secure(cookie_secure())
        .same_site(tower_cookies::cookie::SameSite::Lax)
        .build()
}

fn cookie_secure() -> bool {
    std::env::var("LAKS_COOKIE_SECURE").is_ok_and(|value| value.eq_ignore_ascii_case("true"))
}
