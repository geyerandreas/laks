use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Redirect},
};
use chrono::{DateTime, Duration, Utc};
use cookie::time::SignedDuration;
use laks_appstate::{AppState, Mailer};
use laks_auth::password::verify_password;
use laks_common::{email_address::EmailAddress, user_name::UserName};
use serde::{Deserialize, Serialize};
use std::{str::FromStr, sync::Arc};
use tower_cookies::{Cookie, Cookies};
use url::Url;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

use crate::auth::AuthUser;

const AUTH_COOKIE_NAME: &str = "auth_token";
const AUTH_COOKIE_MAX_AGE: SignedDuration = SignedDuration::hours(24);
const OAUTH_STATE_COOKIE_NAME: &str = "github_oauth_state";
const OAUTH_STATE_COOKIE_MAX_AGE: SignedDuration = SignedDuration::minutes(10);
const GITHUB_PROVIDER_ID: &str = "github";

/// Creates the identity routes.
pub fn create_routes() -> OpenApiRouter<Arc<AppState>> {
    OpenApiRouter::new()
        .routes(routes!(providers))
        .routes(routes!(github_login))
        .routes(routes!(github_callback))
        .routes(routes!(login))
        .routes(routes!(logout))
        .routes(routes!(me, update_me))
        .routes(routes!(register))
        .routes(routes!(change_password))
        .routes(routes!(verify_email))
        .routes(routes!(resend_verification))
        .routes(routes!(forgot_password))
        .routes(routes!(request_password_reset))
        .routes(routes!(reset_password))
}

#[derive(Debug, Serialize, ToSchema)]
struct ProvidersResponse {
    github: bool,
}

#[derive(Debug, Deserialize)]
struct GitHubCallbackQuery {
    code: Option<String>,
    state: Option<String>,
    error: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubTokenResponse {
    access_token: String,
}

#[derive(Debug, Deserialize)]
struct GitHubUser {
    id: u64,
    login: String,
    name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubEmail {
    email: EmailAddress,
    primary: bool,
    verified: bool,
}

#[utoipa::path(
    get,
    path = "/providers",
    tag = "identity",
    responses((status = 200, description = "Enabled identity providers", body = ProvidersResponse))
)]
async fn providers(State(state): State<Arc<AppState>>) -> Json<ProvidersResponse> {
    Json(ProvidersResponse {
        github: state.oauth2.enabled,
    })
}

#[utoipa::path(
    get,
    path = "/github",
    tag = "identity",
    responses(
        (status = 303, description = "Redirect to GitHub authorization"),
        (status = 404, description = "GitHub authentication is disabled")
    )
)]
async fn github_login(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> Result<Redirect, StatusCode> {
    if !state.oauth2.enabled {
        return Err(StatusCode::NOT_FOUND);
    }

    let client_id = state
        .oauth2
        .client_id
        .as_deref()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let redirect_uri = state
        .oauth2
        .redirect_uri
        .as_deref()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let oauth_state = hex::encode(rand::random::<[u8; 32]>());
    let mut authorize_url =
        Url::parse("https://github.com/login/oauth/authorize").map_err(|error| {
            tracing::error!(%error, "Invalid GitHub authorization URL");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;
    authorize_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", redirect_uri)
        .append_pair("scope", &state.oauth2.scopes.join(" "))
        .append_pair("state", &oauth_state);

    cookies.add(oauth_state_cookie(&oauth_state, OAUTH_STATE_COOKIE_MAX_AGE));
    Ok(Redirect::to(authorize_url.as_str()))
}

#[utoipa::path(
    get,
    path = "/github/callback",
    tag = "identity",
    responses(
        (status = 303, description = "Authentication completed"),
        (status = 400, description = "Invalid OAuth state"),
        (status = 404, description = "GitHub authentication is disabled"),
        (status = 502, description = "GitHub authentication failed")
    )
)]
async fn github_callback(
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
    headers: HeaderMap,
    Query(query): Query<GitHubCallbackQuery>,
) -> Result<Redirect, StatusCode> {
    if !state.oauth2.enabled {
        return Err(StatusCode::NOT_FOUND);
    }

    let expected_state = cookies
        .get(OAUTH_STATE_COOKIE_NAME)
        .map(|cookie| cookie.value().to_owned());
    cookies.add(oauth_state_cookie("", SignedDuration::ZERO));
    if expected_state
        .as_deref()
        .is_none_or(|expected| query.state.as_deref() != Some(expected))
    {
        return Err(StatusCode::BAD_REQUEST);
    }
    if query.error.is_some() {
        return Ok(Redirect::to("/login?oauth_error=github"));
    }

    let code = query.code.ok_or(StatusCode::BAD_REQUEST)?;
    let client_id = state
        .oauth2
        .client_id
        .as_deref()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let client_secret = state
        .oauth2
        .client_secret
        .as_deref()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    let redirect_uri = state
        .oauth2
        .redirect_uri
        .as_deref()
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;

    let client = reqwest::Client::new();
    let access_token =
        exchange_github_code(&client, client_id, client_secret, &code, redirect_uri).await?;
    let (provider_account_id, email, name) = github_identity(&client, &access_token).await?;

    let user = match laks_db::users::get_or_create_oauth_user(
        &state.pool,
        GITHUB_PROVIDER_ID,
        &provider_account_id,
        &email,
        &name,
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, "Failed to persist GitHub identity");
        StatusCode::INTERNAL_SERVER_ERROR
    })? {
        laks_db::users::OAuthUser::Authenticated(user) => user,
        laks_db::users::OAuthUser::EmailInUse => {
            return Ok(Redirect::to("/login?oauth_error=email_in_use"));
        }
    };

    let access_token = hex::encode(rand::random::<[u8; 32]>());
    let expires_at = session_expiration()?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok());
    laks_db::users::create_session(
        &state.pool,
        &user.id,
        &access_token,
        expires_at,
        None,
        user_agent,
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, "Failed to create GitHub authentication session");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    cookies.add(auth_cookie(&access_token, AUTH_COOKIE_MAX_AGE));
    Ok(Redirect::to("/"))
}

async fn exchange_github_code(
    client: &reqwest::Client,
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<String, StatusCode> {
    let token = client
        .post("https://github.com/login/oauth/access_token")
        .header(header::ACCEPT, "application/json")
        .form(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("code", code),
            ("redirect_uri", redirect_uri),
        ])
        .send()
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to exchange GitHub OAuth code");
            StatusCode::BAD_GATEWAY
        })?
        .error_for_status()
        .map_err(|error| {
            tracing::error!(%error, "GitHub rejected OAuth code exchange");
            StatusCode::BAD_GATEWAY
        })?
        .json::<GitHubTokenResponse>()
        .await
        .map_err(|error| {
            tracing::error!(%error, "Invalid GitHub token response");
            StatusCode::BAD_GATEWAY
        })?;
    Ok(token.access_token)
}

async fn github_identity(
    client: &reqwest::Client,
    access_token: &str,
) -> Result<(String, EmailAddress, UserName), StatusCode> {
    let github_user = github_api_get::<GitHubUser>(client, "/user", access_token).await?;
    let emails = github_api_get::<Vec<GitHubEmail>>(client, "/user/emails", access_token).await?;
    let Some(email) = emails
        .into_iter()
        .find(|email| email.primary && email.verified)
    else {
        tracing::warn!("GitHub account has no verified primary email");
        return Err(StatusCode::BAD_GATEWAY);
    };
    let name = github_user
        .name
        .and_then(|name| UserName::new(name).ok())
        .or_else(|| UserName::new(github_user.login).ok())
        .ok_or_else(|| {
            tracing::error!("GitHub returned an invalid profile name and login");
            StatusCode::BAD_GATEWAY
        })?;
    Ok((github_user.id.to_string(), email.email, name))
}

async fn github_api_get<T: for<'de> Deserialize<'de>>(
    client: &reqwest::Client,
    path: &str,
    access_token: &str,
) -> Result<T, StatusCode> {
    client
        .get(format!("https://api.github.com{path}"))
        .bearer_auth(access_token)
        .header(header::ACCEPT, "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .header(header::USER_AGENT, "laks")
        .send()
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to fetch GitHub account profile");
            StatusCode::BAD_GATEWAY
        })?
        .error_for_status()
        .map_err(|error| {
            tracing::error!(%error, "GitHub rejected account profile request");
            StatusCode::BAD_GATEWAY
        })?
        .json::<T>()
        .await
        .map_err(|error| {
            tracing::error!(%error, "Invalid GitHub account profile response");
            StatusCode::BAD_GATEWAY
        })
}

type PlainPassword = String;

#[derive(Debug, Deserialize, ToSchema)]
pub struct LoginRequest {
    pub email: EmailAddress,
    pub password: PlainPassword,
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
    pub email_verified: bool,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct UserProfileUpdate {
    pub name: Option<UserName>,
    pub email: Option<EmailAddress>,
}

impl From<UserProfileUpdate> for laks_db::users::UserUpdate {
    fn from(value: UserProfileUpdate) -> Self {
        Self {
            name: value.name,
            email: value.email,
            is_admin: None,
        }
    }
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
            email_verified: user.email_verified,
        }
    }
}

async fn send_verification_email(
    state: &AppState,
    user: &laks_db::users::User,
    mailer: Option<&Mailer>,
) -> Result<(), laks_db::error::DatabaseError> {
    let expires_minutes = match i64::try_from(state.email_verification.expires_minutes) {
        Ok(minutes) => minutes,
        Err(_) => 1440,
    };
    let expires_at = Utc::now() + Duration::minutes(expires_minutes);
    let (raw_token, _) =
        laks_db::email_verification::issue(&state.pool, user.id, &user.email, expires_at).await?;

    let mut verification_url = Url::parse(&format!(
        "{}/verify-email",
        state
            .email_verification
            .frontend_base_url
            .trim_end_matches('/')
    ))
    .map_err(|error| {
        laks_db::error::DatabaseError::DatabaseError(sqlx::Error::Protocol(format!(
            "invalid frontend verification URL: {error}"
        )))
    })?;
    verification_url
        .query_pairs_mut()
        .append_pair("token", &raw_token);

    if let Some(mailer) = mailer {
        mailer.send_in_background(
            user.email.as_ref().to_owned(),
            "Verify your Laks email address".to_owned(),
            format!(
                "<html><body><p>Verify your email address:</p><p><a href=\"{verification_url}\">Verify email</a></p></body></html>"
            ),
        );
    }
    Ok(())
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

#[derive(Debug, Serialize, ToSchema)]
struct GenericMessage {
    message: &'static str,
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
    request_body(
        content = LoginRequest,
        example = json!({
            "email": laks_settings::setup::SETUP_EMAIL,
            "password": laks_settings::setup::SETUP_PASSWORD,
        })
    ),
    responses(
        (status = 200, description = "Authorized", body = LoginResponse),
        (status = 401, description = "Unauthorized"),
        (status = 500, description = "Internal server error")
    ),
)]
pub async fn login(
    cookies: Cookies,
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(payload): Json<LoginRequest>,
) -> Result<Json<LoginResponse>, StatusCode> {
    let user = laks_db::users::get_auth_credentials_by_email(&state.pool, &payload.email)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to fetch login credentials");
            StatusCode::INTERNAL_SERVER_ERROR
        })?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    if !verify_password(&payload.password, &user.password_hash) {
        return Err(StatusCode::UNAUTHORIZED);
    }

    let access_token = hex::encode(rand::random::<[u8; 32]>());
    let expires_at = session_expiration()?;
    let user_agent = headers
        .get(header::USER_AGENT)
        .and_then(|value| value.to_str().ok());
    laks_db::users::create_session(
        &state.pool,
        &user.user_id,
        &access_token,
        expires_at,
        None,
        user_agent,
    )
    .await
    .map_err(|error| {
        tracing::error!(%error, "Failed to create authentication session");
        StatusCode::INTERNAL_SERVER_ERROR
    })?;

    cookies.add(auth_cookie(&access_token, AUTH_COOKIE_MAX_AGE));

    Ok(Json(LoginResponse {
        access_token,
        token_type: "Bearer",
    }))
}

/// Logout and revoke the current session.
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
    AuthUser { session, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    cookies: Cookies,
) -> Result<impl IntoResponse, StatusCode> {
    let deleted = laks_db::users::delete_session(&state.pool, &session.id)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to delete authentication session");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    if !deleted {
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
    security(
        ("session_cookie" = [])
    )
)]
async fn me(AuthUser { user, .. }: AuthUser) -> Json<IdentityResponse> {
    Json(IdentityResponse::from(user))
}

/// Update the authenticated user's profile.
#[utoipa::path(
    post,
    path = "/me/update",
    tag = "identity",
    request_body = UserProfileUpdate,
    responses(
        (status = 200, description = "Current identity updated", body = IdentityResponse),
        (status = 401, description = "Unauthorized"),
        (status = 409, description = "Email address is already in use"),
        (status = 500, description = "Internal server error")
    ),
    security(
        ("session_cookie" = [])
    )
)]
async fn update_me(
    AuthUser { user_id, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UserProfileUpdate>,
) -> Result<Json<IdentityResponse>, StatusCode> {
    let user = laks_db::users::update(&state.pool, &user_id, &payload.into())
        .await
        .map_err(|error| match error {
            sqlx::Error::RowNotFound => StatusCode::UNAUTHORIZED,
            sqlx::Error::Database(error) if error.is_unique_violation() => StatusCode::CONFLICT,
            error => {
                tracing::error!(%error, "Failed to update current identity");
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
    security(
        ("session_cookie" = [])
    )
)]
async fn verify_email(
    State(state): State<Arc<AppState>>,
    Json(request): Json<TokenRequest>,
) -> impl IntoResponse {
    match laks_db::email_verification::verify(&state.pool, &request.token).await {
        Ok(true) => (
            StatusCode::OK,
            Json(GenericMessage {
                message: "Email verified",
            }),
        )
            .into_response(),
        Ok(false) => (
            StatusCode::BAD_REQUEST,
            Json(GenericMessage {
                message: "Invalid or expired verification token",
            }),
        )
            .into_response(),
        Err(error) => {
            tracing::error!(%error, "Failed to verify email");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(GenericMessage {
                    message: "Unable to verify email",
                }),
            )
                .into_response()
        }
    }
}

#[utoipa::path(
    post,
    path = "/resend-verification",
    tag = "identity",
    request_body = EmailRequest,
    responses(
        (status = 501, description = "Email verification is not configured")
    ),
    security(
        ("session_cookie" = [])
    )
)]
async fn resend_verification(
    State(state): State<Arc<AppState>>,
    Json(request): Json<EmailRequest>,
) -> (StatusCode, Json<GenericMessage>) {
    if state.resend_limiter.allow(&request.email) {
        if let Ok(email) = EmailAddress::from_str(&request.email) {
            if let Ok(Some(user)) = laks_db::users::get_by_email(&state.pool, &email).await {
                if !user.email_verified {
                    if let Err(error) =
                        send_verification_email(&state, &user, state.mailer.as_ref()).await
                    {
                        tracing::error!(%error, "Failed to create resend verification email");
                    }
                }
            }
        }
    }

    (
        StatusCode::ACCEPTED,
        Json(GenericMessage {
            message: "If an eligible account exists, a verification email will be sent",
        }),
    )
}

#[utoipa::path(
    post,
    path = "/forgot-password",
    tag = "identity",
    request_body = EmailRequest,
    responses(
        (status = 501, description = "Password reset email delivery is not configured")
    ),security(
        ("session_cookie" = [])
    )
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
    security(
        ("session_cookie" = [])
    )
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
    security(
        ("session_cookie" = [])
    )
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
    State(state): State<Arc<AppState>>,
    Json(payload): Json<Register>,
) -> Result<(StatusCode, Json<RegisterResponse>), StatusCode> {
    let name = UserName::new(payload.name).map_err(|_| StatusCode::BAD_REQUEST)?;
    let email = EmailAddress::from_str(&payload.email).map_err(|_| StatusCode::BAD_REQUEST)?;

    let user = laks_db::users::create(
        &state.pool,
        &laks_db::users::UserCreate {
            is_admin: false,
            name,
            email,
            password: payload.password,
        },
    )
    .await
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
    })?;

    if let Err(error) = send_verification_email(&state, &user, state.mailer.as_ref()).await {
        tracing::error!(%error, "Failed to create registration verification email");
    }

    Ok((StatusCode::CREATED, Json(RegisterResponse::from(user))))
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
    security(
        ("session_cookie" = [])
    )
)]
async fn change_password(
    AuthUser { user_id, .. }: AuthUser,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<ChangePasswordRequest>,
) -> Result<StatusCode, StatusCode> {
    match crate::identity_service::change_password(
        &state.pool,
        &user_id,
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

fn session_expiration() -> Result<DateTime<Utc>, StatusCode> {
    Utc::now()
        .checked_add_signed(Duration::hours(24))
        .ok_or_else(|| {
            tracing::error!("Failed to calculate session expiration");
            StatusCode::INTERNAL_SERVER_ERROR
        })
}

fn oauth_state_cookie(value: &str, max_age: SignedDuration) -> Cookie<'static> {
    Cookie::build((OAUTH_STATE_COOKIE_NAME, value.to_owned()))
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
