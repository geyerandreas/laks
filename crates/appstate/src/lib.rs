use axum::extract::FromRef;
use laks_settings::database::DbPool;
use laks_settings::oauth2::OAuth2;
use laks_storage::file::FileStorage;

mod mailer;

pub use mailer::Mailer;

#[derive(Clone)]
pub struct AppState {
    pub pool: DbPool,
    pub storage: FileStorage,
    pub oauth2: OAuth2,
    pub mailer: Option<Mailer>,
}

impl FromRef<AppState> for DbPool {
    fn from_ref(input: &AppState) -> Self {
        input.pool.clone()
    }
}

impl FromRef<AppState> for FileStorage {
    fn from_ref(input: &AppState) -> Self {
        input.storage.clone()
    }
}
