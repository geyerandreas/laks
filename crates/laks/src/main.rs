use laks_appstate::AppState;
use laks_auth::jwt::JwtService;
use laks_db::users::{User, UserCreate, create};
use laks_settings::{
    cli::{CliResult, ResolvedSettings, parse_cli},
    log::{Log, LogFormat},
    setup::Setup,
};
use laks_storage::file::FileStorage;
use sqlx::SqlitePool;
use std::{
    net::SocketAddr,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};
use tracing::{error, info, trace};
use tracing_subscriber::fmt::format;

mod auth;
mod openapi;
pub mod packages;
mod registry;
mod routes;

#[tokio::main]
async fn main() {
    let cli = parse_cli();

    match cli {
        CliResult::RunServer(resolved) => run_server(resolved).await,
        CliResult::InitConfig => {}
        CliResult::ShowConfig => {}
        #[cfg(debug_assertions)]
        CliResult::SeedDatabase { count, resolved } => seed_database(resolved, count).await,
    }
}

#[cfg(debug_assertions)]
async fn seed_database(resolved: ResolvedSettings, count: usize) {
    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&resolved.settings.database.db)
        .await
        .unwrap_or_else(|error| {
            eprintln!("Error connecting to database: {error}");
            std::process::exit(1);
        });

    laks_db::migrate(&pool).await.unwrap_or_else(|error| {
        eprintln!("Error running database migrations: {error}");
        std::process::exit(1);
    });

    let wheels = laks_settings::seed::generate_fake_wheels(
        &resolved.settings.registry.data_directory,
        count,
    )
    .unwrap_or_else(|error| {
        eprintln!("Error generating wheel files: {error}");
        std::process::exit(1);
    });

    for wheel in wheels {
        let package = laks_db::registry::add_package(&pool, &wheel.name)
            .await
            .unwrap_or_else(|error| {
                eprintln!("Error seeding package {}: {error}", wheel.name);
                std::process::exit(1);
            });

        let release = laks_db::registry::add_release(
            &pool,
            package.id,
            &wheel.version,
            Some(&wheel.summary),
            Some(&wheel.description),
            Some("text/plain"),
            Some(&wheel.author),
            Some(&wheel.author_email),
            Some(&wheel.license),
            Some(&wheel.requires_python),
        )
        .await
        .unwrap_or_else(|error| {
            eprintln!(
                "Error seeding release {} {}: {error}",
                wheel.name, wheel.version
            );
            std::process::exit(1);
        });

        let wheel_size = i64::try_from(
            std::fs::metadata(&wheel.path)
                .unwrap_or_else(|error| {
                    eprintln!("Error reading wheel {}: {error}", wheel.filename);
                    std::process::exit(1);
                })
                .len(),
        )
        .unwrap_or(i64::MAX);

        let wheel_file = laks_db::registry::add_release_file(
            &pool,
            release.id,
            &wheel.filename,
            "bdist_wheel",
            "py3",
            Some("none"),
            Some("any"),
            wheel_size,
            &wheel.sha256_hash,
            None,
            &wheel.file_path,
            false,
            None,
        )
        .await
        .unwrap_or_else(|error| {
            eprintln!("Error seeding package file {}: {error}", wheel.filename);
            std::process::exit(1);
        });
        seed_file_downloads(&pool, wheel_file.id, wheel.download_count)
            .await
            .unwrap_or_else(|error| {
                eprintln!("Error seeding downloads for {}: {error}", wheel.filename);
                std::process::exit(1);
            });

        let source_dist = &wheel.source_dist;
        let source_size = i64::try_from(
            std::fs::metadata(&source_dist.path)
                .unwrap_or_else(|error| {
                    eprintln!(
                        "Error reading source distribution {}: {error}",
                        source_dist.filename
                    );
                    std::process::exit(1);
                })
                .len(),
        )
        .unwrap_or(i64::MAX);
        let source_file = laks_db::registry::add_release_file(
            &pool,
            release.id,
            &source_dist.filename,
            "sdist",
            "source",
            None,
            None,
            source_size,
            &source_dist.sha256_hash,
            None,
            &source_dist.file_path,
            false,
            None,
        )
        .await
        .unwrap_or_else(|error| {
            eprintln!(
                "Error seeding package file {}: {error}",
                source_dist.filename
            );
            std::process::exit(1);
        });
        seed_file_downloads(&pool, source_file.id, source_dist.download_count)
            .await
            .unwrap_or_else(|error| {
                eprintln!(
                    "Error seeding downloads for {}: {error}",
                    source_dist.filename
                );
                std::process::exit(1);
            });
    }

    println!(
        "Generated {} fake project(s) in {}",
        count, resolved.settings.registry.data_directory
    );
}

#[cfg(debug_assertions)]
async fn seed_file_downloads(
    pool: &SqlitePool,
    file_id: i32,
    download_count: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO daily_file_downloads (file_id, download_date, download_count)
         VALUES ($1, DATE('now'), $2)
         ON CONFLICT(file_id, download_date) DO NOTHING",
    )
    .bind(file_id)
    .bind(download_count)
    .execute(pool)
    .await
    .map(|_| ())
}

async fn run_server(settings: ResolvedSettings) {
    init_tracing(&settings.settings.log);

    let storage = init_storage(&settings);

    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&settings.settings.database.db)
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

    let address = SocketAddr::from((settings.settings.local.id, settings.settings.local.port));

    let listener = tokio::net::TcpListener::bind(address)
        .await
        .unwrap_or_else(|_| panic!("Failed to bind to address: {address}"));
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
