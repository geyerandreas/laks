use std::env;
use std::process::Command;

use laks_settings::{
    seed::{Package, generate_wheel_file},
    settings::Settings,
};

#[tokio::test]
async fn test_database_opens_in_configured_base_directory() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let settings = Settings::default().with_base_directory(temp_dir.path().to_str().unwrap());

    let pool = sqlx::sqlite::SqlitePoolOptions::new()
        .connect(&settings.database.db)
        .await
        .unwrap();

    assert!(temp_dir.path().join("laks.sqlite").exists());
    pool.close().await;
}

#[tokio::test]
async fn test_upload_and_install_lifecycle() {
    let temp_dir = tempfile::TempDir::new().unwrap();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let settings = Settings::default().with_base_directory(&temp_dir);
    let base_url = format!("http://{address}");

    unsafe { env::set_var("LAKS_JWT_SECRET", "test-secret") };
    let server = tokio::spawn(laks::run_server_with_listener(
        laks_settings::cli::ResolvedSettings { settings },
        listener,
    ));

    let package = Package::sample();
    let wheel = generate_wheel_file(&temp_dir, package).unwrap();

    let upload_url = format!("{base_url}/api/v1/registry/simple/upload");
    let output = tokio::task::spawn_blocking(move || {
        Command::new("uv")
            .args([
                "publish",
                "--publish-url",
                &upload_url,
                "--username",
                "__token__",
                "--password",
                "test-token",
                "--trusted-publishing",
                "never",
            ])
            .arg(&wheel.path)
            .output()
    })
    .await
    .expect("uv publish task should finish")
    .expect("failed to run uv publish");

    server.abort();
    assert!(matches!(server.await, Err(error) if error.is_cancelled()));

    assert!(
        output.status.success(),
        "uv publish failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}
