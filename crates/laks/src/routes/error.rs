use axum::{
    http::StatusCode,
    response::{IntoResponse, Response},
};
use laks_http::ProblemDetails;

pub enum RegistryError {
    InvalidProjectName(String),
    ProjectNotFound(String),
    Internal(anyhow::Error),
}

impl From<laks_db::error::ProjectDatabaseError> for RegistryError {
    fn from(error: laks_db::error::ProjectDatabaseError) -> Self {
        match error {
            laks_db::error::ProjectDatabaseError::ProjectNotFound(project) => {
                Self::ProjectNotFound(project)
            }
            _ => Self::Internal(anyhow::Error::new(error)),
        }
    }
}

impl IntoResponse for RegistryError {
    fn into_response(self) -> Response {
        let problem = match self {
            Self::InvalidProjectName(project) => ProblemDetails::new(
                StatusCode::BAD_REQUEST,
                "Invalid project name",
                format!("'{project}' is not a valid Python project name."),
            ),
            Self::ProjectNotFound(project) => ProblemDetails::new(
                StatusCode::NOT_FOUND,
                "Project not found",
                format!("No project named '{project}' exist on this index."),
            ),
            Self::Internal(err) => {
                // Log the internal error details server-side without leaking them to clients
                tracing::error!(error = ?err, "Internal index error");
                ProblemDetails::new(
                    StatusCode::INTERNAL_SERVER_ERROR,
                    "Internal server error",
                    "An unexpected error occurred while processing the index request.",
                )
            }
        };
        problem.into_response()
    }
}
