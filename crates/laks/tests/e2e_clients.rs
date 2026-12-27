use std::process::Command;

use laks_settings::{
    seed::{Package, generate_wheel_file},
    settings::Settings,
};
use reqwest::header::{COOKIE, SET_COOKIE, WWW_AUTHENTICATE};

#[tokio::test]
async fn test_upload_and_install_lifecycle() -> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let mut settings = Settings::default();
    settings.database =
        laks_settings::DatabaseConfig::Sqlite(laks_settings::database::SqliteConfig {
            path: temp_dir.path().join("laks.sqlite"),
        });
    settings.registry = settings.registry.with_base_directory(temp_dir.path());
    let base_url = format!("http://{address}");

    let server = tokio::spawn(laks::run_server_with_listener(
        laks_settings::cli::ResolvedSettings {
            settings,
            config_path: None,
        },
        listener,
    ));

    let client = reqwest::Client::new();
    let register = client
        .post(format!("{base_url}/api/v1/identity/register"))
        .json(&serde_json::json!({
            "name": "Upload Test",
            "email": "upload@example.com",
            "password": "test-password"
        }))
        .send()
        .await?;
    assert_eq!(register.status(), reqwest::StatusCode::CREATED);

    let login = client
        .post(format!("{base_url}/api/v1/identity/login"))
        .json(&serde_json::json!({
            "email": "upload@example.com",
            "password": "test-password"
        }))
        .send()
        .await?;
    assert_eq!(login.status(), reqwest::StatusCode::OK);
    let cookie = login
        .headers()
        .get(SET_COOKIE)
        .ok_or_else(|| std::io::Error::other("login response did not set a cookie"))?
        .to_str()?
        .split(';')
        .next()
        .ok_or_else(|| std::io::Error::other("login response contained an invalid cookie"))?
        .to_owned();

    let token_response = client
        .post(format!("{base_url}/api/v1/tokens"))
        .header(COOKIE, &cookie)
        .json(&serde_json::json!({
            "name": "uv publish",
            "scopes": ["packages:publish"],
            "allowedPackages": ["lorem"],
            "expiresInDays": 30
        }))
        .send()
        .await?;
    assert_eq!(token_response.status(), reqwest::StatusCode::CREATED);
    let token_response: serde_json::Value = token_response.json().await?;
    assert!(token_response.get("token_hash").is_none());
    let token = token_response
        .get("token")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| std::io::Error::other("token creation response did not include a token"))?
        .to_owned();

    let read_token_response = client
        .post(format!("{base_url}/api/v1/tokens"))
        .header(COOKIE, &cookie)
        .json(&serde_json::json!({
            "name": "read-only",
            "scopes": ["packages:read"]
        }))
        .send()
        .await?;
    assert_eq!(read_token_response.status(), reqwest::StatusCode::CREATED);
    let read_token_response: serde_json::Value = read_token_response.json().await?;
    let read_token = read_token_response
        .get("token")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| std::io::Error::other("token creation response did not include a token"))?;

    let invalid_upload = client
        .post(format!("{base_url}/api/v1/registry/upload"))
        .basic_auth("__token__", Some("invalid-token"))
        .send()
        .await?;
    assert_eq!(invalid_upload.status(), reqwest::StatusCode::UNAUTHORIZED);
    assert_eq!(
        invalid_upload
            .headers()
            .get(WWW_AUTHENTICATE)
            .and_then(|value| value.to_str().ok()),
        Some("Basic realm=\"pypi\"")
    );

    let read_only_upload = client
        .post(format!("{base_url}/api/v1/registry/upload"))
        .basic_auth("__token__", Some(read_token))
        .send()
        .await?;
    assert_eq!(read_only_upload.status(), reqwest::StatusCode::FORBIDDEN);

    let listed_tokens = client
        .get(format!("{base_url}/api/v1/tokens"))
        .header(COOKIE, &cookie)
        .send()
        .await?;
    assert_eq!(listed_tokens.status(), reqwest::StatusCode::OK);
    let listed_tokens: serde_json::Value = listed_tokens.json().await?;
    assert_eq!(listed_tokens.as_array().map(Vec::len), Some(2));
    assert!(
        listed_tokens
            .as_array()
            .is_some_and(|tokens| tokens.iter().all(|token| token.get("token_hash").is_none()))
    );

    let package = Package::sample();
    let wheel = generate_wheel_file(&temp_dir, package)?;

    let upload_url = format!("{base_url}/api/v1/registry/upload");
    let publish_token = token.clone();
    let output = tokio::task::spawn_blocking(move || {
        Command::new("uv")
            .args([
                "publish",
                "--publish-url",
                &upload_url,
                "--username",
                "__token__",
                "--password",
                &publish_token,
                "--trusted-publishing",
                "never",
            ])
            .arg(&wheel.path)
            .output()
    })
    .await??;

    server.abort();
    assert!(matches!(server.await, Err(error) if error.is_cancelled()));

    assert!(
        output.status.success(),
        "uv publish failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let revoked = client
        .delete(format!(
            "{base_url}/api/v1/tokens/{}",
            token_response["id"].as_str().ok_or_else(|| {
                std::io::Error::other("token creation response did not include an ID")
            })?
        ))
        .header(COOKIE, &cookie)
        .send()
        .await?;
    assert_eq!(revoked.status(), reqwest::StatusCode::NO_CONTENT);
    let revoked_upload = client
        .post(format!("{base_url}/api/v1/registry/upload"))
        .basic_auth("__token__", Some(token))
        .send()
        .await?;
    assert_eq!(revoked_upload.status(), reqwest::StatusCode::UNAUTHORIZED);
    Ok(())
}
