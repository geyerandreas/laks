mod auth;
mod openapi;
mod registry;
mod routes;

use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use laks_appstate::AppState;
use laks_auth::jwt::JwtService;
use laks_db::users::{User, UserCreate, create};
use laks_settings::{
    cli::ResolvedSettings,
    log::{Log, LogFormat},
    setup::Setup,
};
use laks_storage::file::FileStorage;
use sqlx::SqlitePool;
use tracing::{error, info, trace};
use tracing_subscriber::fmt::format;

pub async fn run_server(settings: ResolvedSettings) {
    run_server_inner(settings, None).await;
}

pub async fn run_server_with_listener(
    settings: ResolvedSettings,
    listener: tokio::net::TcpListener,
) {
    run_server_inner(settings, Some(listener)).await;
}

async fn run_server_inner(settings: ResolvedSettings, listener: Option<tokio::net::TcpListener>) {
    init_tracing(&settings.settings.log);

    let storage = init_storage(&settings);

    let connection_string = match &settings.settings.database {
        laks_settings::DatabaseConfig::Sqlite(sqlite_config) => {
            info!("Using SQLite database at {}", sqlite_config.path.display());
            sqlite_config.connection_string()
        }
    };

    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&connection_string)
        .await
        .expect("successful database connect");

    laks_db::migrate(&pool)
        .await
        .expect("successful database migration");

    if laks_db::users::no_user_exists(&pool)
        .await
        .expect("users table should be searchable")
    {
        let _ = add_initial_admin_account(&pool, settings.settings.setup)
            .await
            .expect("initial admin account should be created");
    }

    let jwt_secret = std::env::var("LAKS_JWT_SECRET").expect("LAKS_JWT_SECRET must be set");
    let jwt = JwtService::new(jwt_secret);

    let app = routes::create_router(AppState { pool, jwt, storage });

    let listener = match listener {
        Some(listener) => listener,
        None => {
            let address = SocketAddr::from(settings.settings.local);
            tokio::net::TcpListener::bind(address)
                .await
                .unwrap_or_else(|_| panic!("Failed to bind to address: {address}"))
        }
    };
    let address = listener
        .local_addr()
        .unwrap_or_else(|error| panic!("Failed to determine bound address: {error}"));
    info!("The server has been started on http://{address}");

    let shutdown = Arc::new(AtomicBool::new(false));
    let shutdown_clone = shutdown.clone();

    let shutdown_signal = async move {
        #[cfg(unix)]
        {
            let mut sigterm =
                tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
                    .expect("failed to install SIGTERM handler");

            tokio::select! {
                _ = tokio::signal::ctrl_c() => {
                    trace!("SIGINT received, initiating graceful shutdown...");
                }
                _ = sigterm.recv() => {
                    trace!("SIGTERM received, initiating graceful shutdown...");
                }
            }
        }
        #[cfg(not(unix))]
        {
            tokio::signal::ctrl_c()
                .await
                .expect("failed to install Ctrl+C handler");
            trace!("SIGINT received, initiating graceful shutdown...");
        }

        shutdown_clone.store(true, Ordering::SeqCst);
    };

    let server = axum::serve(listener, app).with_graceful_shutdown(shutdown_signal);

    if let Err(e) = server.await {
        error!("Server error: {e}");
    }

    info!("Server has shut down gracefully");
}

fn init_tracing(log: &Log) {
    let builder = tracing_subscriber::fmt().with_env_filter(format!(
        "{},mio::poll=error,want=error,sqlx::query=error,sqlx::postgres=warn,\
                sea_orm_migration=warn,cargo=error,globset=warn,\
                hyper=warn,_=warn,reqwest=warn,tower_http={},\
                object_store::aws::builder=error,h2=error",
        log.level, log.level_web_server
    ));

    match log.format {
        LogFormat::Compact => builder.event_format(format().compact()).init(),
        LogFormat::Pretty => builder.event_format(format().pretty()).init(),
        LogFormat::Json => builder.event_format(format().json()).init(),
    }
}

fn init_storage(settings: &ResolvedSettings) -> FileStorage {
    FileStorage::new(&settings.settings.registry.data_directory)
        .expect("the file storage should be created successfully")
}

pub async fn add_initial_admin_account(
    pool: &SqlitePool,
    user: Setup,
) -> laks_db::error::Result<User> {
    create(pool, &UserCreate::from(user)).await
}
