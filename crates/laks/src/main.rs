use laks::run_server;
use laks_settings::cli::{CliResult, parse_cli};
use laks_settings::{cli::ResolvedSettings, database::DbPool};

pub mod packages;

#[tokio::main]
async fn main() {
    let cli = parse_cli();

    match cli {
        CliResult::RunServer(resolved) => {
            if !run_server(resolved).await {
                std::process::exit(1);
            }
        }
        CliResult::InitConfig => {}
        CliResult::ShowConfig => {}
        #[cfg(debug_assertions)]
        CliResult::SeedDatabase { count, resolved } => seed_database(resolved, count).await,
    }
}

#[cfg(debug_assertions)]
async fn seed_database(resolved: ResolvedSettings, count: usize) {
    let pool = resolved
        .settings
        .database
        .connect()
        .await
        .expect("successful database connect");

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

    let content_type = laks_storage::pkginfo::DescriptionContentType {
        media_type: laks_storage::pkginfo::DescriptionMediaType::Markdown {
            variant: laks_storage::pkginfo::MarkdownVariant::Gfm,
        },
        ..Default::default()
    };
    let content_type = content_type.as_str();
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
            Some(content_type.as_ref()),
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
    pool: &DbPool,
    file_id: i32,
    download_count: i64,
) -> Result<(), sqlx::Error> {
    match pool {
        DbPool::Sqlite(pool) => sqlx::query(
            "INSERT INTO daily_file_downloads (file_id, download_date, download_count)
         VALUES ($1, DATE('now'), $2)
         ON CONFLICT(file_id, download_date) DO NOTHING",
        )
        .bind(file_id)
        .bind(download_count)
        .execute(pool)
        .await
        .map(|_| ()),
        DbPool::Postgres(pool) => sqlx::query(
            "INSERT INTO daily_file_downloads (file_id, download_date, download_count)
         VALUES ($1, CURRENT_DATE, $2)
         ON CONFLICT(file_id, download_date) DO NOTHING",
        )
        .bind(file_id)
        .bind(download_count)
        .execute(pool)
        .await
        .map(|_| ()),
    }
}
