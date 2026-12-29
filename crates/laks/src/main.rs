use laks::run_server;
#[cfg(debug_assertions)]
use laks_db::{
    Database, RegistryStore,
    registry::{NewRelease, NewReleaseFile},
};
use laks_settings::cli::ResolvedSettings;
use laks_settings::cli::{CliResult, parse_cli};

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
    let database = Database::connect(&resolved.settings.database)
        .await
        .unwrap_or_else(|error| {
            eprintln!("Error connecting to or migrating the database: {error}");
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
        let package = database
            .add_package(&wheel.name)
            .await
            .unwrap_or_else(|error| {
                eprintln!("Error seeding package {}: {error}", wheel.name);
                std::process::exit(1);
            });

        let release = database
            .add_release(NewRelease {
                summary: Some(&wheel.summary),
                description_text: Some(&wheel.description),
                description_content_type: Some(content_type.as_ref()),
                author: Some(&wheel.author),
                author_email: Some(&wheel.author_email),
                license: Some(&wheel.license),
                requires_python: Some(&wheel.requires_python),
                ..NewRelease::new(package.id, &wheel.version)
            })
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

        let wheel_file = database
            .add_release_file(NewReleaseFile {
                release_id: release.id,
                filename: &wheel.filename,
                package_type: "bdist_wheel",
                python_version: "py3",
                abi_tag: Some("none"),
                platform_tag: Some("any"),
                size_bytes: wheel_size,
                sha256_digest: &wheel.sha256_hash,
                md5_digest: None,
                storage_path: &wheel.file_path,
                has_metadata: false,
                metadata_sha256: None,
            })
            .await
            .unwrap_or_else(|error| {
                eprintln!("Error seeding package file {}: {error}", wheel.filename);
                std::process::exit(1);
            });
        database
            .add_file_downloads(wheel_file.id, wheel.download_count)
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
        let source_file = database
            .add_release_file(NewReleaseFile {
                release_id: release.id,
                filename: &source_dist.filename,
                package_type: "sdist",
                python_version: "source",
                abi_tag: None,
                platform_tag: None,
                size_bytes: source_size,
                sha256_digest: &source_dist.sha256_hash,
                md5_digest: None,
                storage_path: &source_dist.file_path,
                has_metadata: false,
                metadata_sha256: None,
            })
            .await
            .unwrap_or_else(|error| {
                eprintln!(
                    "Error seeding package file {}: {error}",
                    source_dist.filename
                );
                std::process::exit(1);
            });
        database
            .add_file_downloads(source_file.id, source_dist.download_count)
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
