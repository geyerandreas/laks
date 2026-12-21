use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use laks_appstate::AppState;
use laks_common::email_address::EmailAddress;
use laks_common::user_name::UserName;
use laks_db::users::User;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use utoipa::ToSchema;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;
use uuid::Uuid;

/// Creates the user management routes
pub fn create_routes() -> OpenApiRouter<Arc<AppState>> {
    OpenApiRouter::new()
        // User CRUD
        .routes(routes!(list_users, add))
        .routes(routes!(delete, get, update))
}

#[derive(Serialize, ToSchema)]
struct UserPublic {
    id: Uuid,
    email: EmailAddress,
    name: UserName,
}

impl From<User> for UserPublic {
    fn from(value: User) -> Self {
        Self {
            id: value.id,
            email: value.email,
            name: value.name,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UserCreate {
    pub name: UserName,
    pub email: EmailAddress,
    pub password: String,
    pub is_admin: bool,
}

impl From<UserCreate> for laks_db::users::UserCreate {
    fn from(value: UserCreate) -> Self {
        Self {
            name: value.name,
            email: value.email,
            password: value.password,
            is_admin: value.is_admin,
        }
    }
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct UserUpdate {
    pub name: Option<UserName>,
    pub email: Option<EmailAddress>,
    pub is_admin: Option<bool>,
}

impl From<UserUpdate> for laks_db::users::UserUpdate {
    fn from(value: UserUpdate) -> Self {
        Self {
            name: value.name,
            email: value.email,
            is_admin: value.is_admin,
        }
    }
}

/// List all users
#[utoipa::path(
    get,
    path = "/",
    tag = "users",
    responses(
        (status = 200, description = "List of all users"),
        (status = 500, description = "Internal server error"),
    ),
)]
async fn list_users(
    State(state): State<Arc<AppState>>,
) -> Result<Json<Vec<UserPublic>>, StatusCode> {
    let users = laks_db::users::get_all(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(users.into_iter().map(UserPublic::from).collect()))
}

/// Create a new user
#[utoipa::path(
    post,
    path = "/",
    tag = "users",
    request_body = UserCreate,
    responses(
        (status = 201, description = "User created successfully"),
        (status = 500, description = "Internal server error")
    ),
)]
async fn add(
    State(state): State<Arc<AppState>>,
    Json(payload): Json<UserCreate>,
) -> Result<(StatusCode, Json<UserPublic>), StatusCode> {
    let user = laks_db::users::UserCreate::from(payload);

    let x = laks_db::users::create(&state.pool, &user)
        .await
        // .map(|user| (StatusCode::CREATED, Json(user)))
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok((StatusCode::CREATED, Json(UserPublic::from(x))))
}

/// Delete a user
#[utoipa::path(
    delete,
    path = "/{id}",
    tag = "users",
    params(
        ("id" = String, Path, description = "User ID")
    ),
    responses(
        (status = 204, description = "User deleted successfully"),
        (status = 404, description = "User does not exist"),
        (status = 500, description = "Internal server error")
    ),
)]
pub async fn delete(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> Result<StatusCode, StatusCode> {
    let deleted = laks_db::users::delete(&state.pool, &id)
        .await
        .map_err(|error| {
            tracing::error!(%error, "Failed to delete user");
            StatusCode::INTERNAL_SERVER_ERROR
        })?;

    if deleted {
        Ok(StatusCode::NO_CONTENT)
    } else {
        Err(StatusCode::NOT_FOUND)
    }
}

/// Get a user
#[utoipa::path(
    get,
    path = "/{id}",
    tag = "users",
    params(
        ("id" = String, Path, description = "User ID")
    ),
    responses(
        (status = 200, description = "Found user"),
        (status = 404, description = "User does not exist"),
    ),
)]
async fn get(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
) -> Result<Json<UserPublic>, StatusCode> {
    let user = laks_db::users::get(&state.pool, &id)
        .await
        .map_err(|_| StatusCode::NOT_FOUND)?;

    Ok(Json(UserPublic::from(user)))
}

/// Update a user
#[utoipa::path(
    patch,
    path = "/{id}",
    tag = "users",
    request_body = UserUpdate,
    params(
        ("id" = String, Path, description = "User ID")
    ),
    responses(
        (status = 500, description = "Internal server error")
    ),
)]
async fn update(
    State(state): State<Arc<AppState>>,
    Path(id): Path<Uuid>,
    Json(payload): Json<UserUpdate>,
) -> Result<Json<UserPublic>, StatusCode> {
    let user = laks_db::users::update(&state.pool, &id, &payload.into())
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    Ok(Json(UserPublic::from(user)))
}
