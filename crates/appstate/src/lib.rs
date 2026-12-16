use axum::extract::FromRef;
use laks_auth::jwt::JwtService;
use laks_settings::database::DbPool;
use laks_storage::file::FileStorage;

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub jwt: JwtService,
    pub storage: FileStorage,
}

impl FromRef<AppState> for DbPool {
    fn from_ref(input: &AppState) -> Self {
        input.pool.clone()
    }
}

impl FromRef<AppState> for JwtService {
    fn from_ref(input: &AppState) -> Self {
        input.jwt.clone()
    }
}

impl FromRef<AppState> for FileStorage {
    fn from_ref(input: &AppState) -> Self {
        input.storage.clone()
    }
}
