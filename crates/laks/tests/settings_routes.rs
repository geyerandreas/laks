use laks_settings::{DatabaseConfig, database::SqliteConfig, settings::Settings};
use reqwest::{
    StatusCode,
    header::{COOKIE, SET_COOKIE},
};

/// End-to-end coverage for `routes/settings.rs`: admin-only access, the
/// GET/PUT round trip (including that other config file sections survive a
/// PUT), postgres password keep/clear/set semantics, the `restart_required`
/// indicator, and the `test-connection` endpoint.
#[tokio::test]
async fn database_settings_routes_are_admin_gated_and_round_trip_correctly()
-> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let config_path = temp_dir.path().join("laks.toml");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let base_url = format!("http://{address}");

    let mut settings = Settings::default();
    settings.database = DatabaseConfig::Sqlite(SqliteConfig {
        path: temp_dir.path().join("laks.sqlite"),
    });
    settings.registry = settings.registry.with_base_directory(temp_dir.path());
    settings.setup.admin_password = "settings-test-password".to_owned();
    // Persist the exact settings the server is about to start with, so a PUT
    // later in this test round-trips against a known file instead of
    // whatever `Settings::default()` would produce for a missing file.
    std::fs::write(&config_path, toml::to_string_pretty(&settings)?)?;

    let server = tokio::spawn(laks::run_server_with_listener(
        laks_settings::cli::ResolvedSettings {
            settings,
            config_path: Some(config_path.clone()),
        },
        listener,
    ));
    let client = reqwest::Client::new();

    let admin_cookie = login(
        &client,
        &base_url,
        "admin@example.com",
        "settings-test-password",
    )
    .await?
    .ok_or("admin login did not set a cookie")?;

    // Unauthenticated requests are rejected outright.
    let unauthenticated = client
        .get(format!("{base_url}/api/v1/settings/database"))
        .send()
        .await?;
    assert_eq!(unauthenticated.status(), StatusCode::UNAUTHORIZED);

    // A non-admin user is authenticated but still forbidden.
    let register = client
        .post(format!("{base_url}/api/v1/identity/register"))
        .json(&serde_json::json!({
            "name": "Regular User",
            "email": "regular@example.com",
            "password": "regular-password"
        }))
        .send()
        .await?;
    assert_eq!(register.status(), StatusCode::CREATED);
    let regular_cookie = login(
        &client,
        &base_url,
        "regular@example.com",
        "regular-password",
    )
    .await?
    .ok_or("regular user login did not set a cookie")?;
    let forbidden = client
        .get(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &regular_cookie)
        .send()
        .await?;
    assert_eq!(forbidden.status(), StatusCode::FORBIDDEN);

    // The admin can read the live (sqlite) settings; nothing is env-overridden
    // and no restart is pending yet.
    let initial: serde_json::Value = client
        .get(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(initial["database"]["type"], "sqlite");
    assert_eq!(
        initial["database"]["path"],
        temp_dir
            .path()
            .join("laks.sqlite")
            .to_string_lossy()
            .into_owned()
    );
    assert_eq!(initial["restart_required"], false);
    for field in [
        "backend", "path", "host", "port", "database", "user", "password", "sslmode",
    ] {
        assert_eq!(
            initial["env_overrides"][field], false,
            "expected env_overrides.{field} to be false, got {initial}"
        );
    }

    // Changing the sqlite path persists to the config file, preserves other
    // sections, and now requires a restart to take effect.
    let other_path = temp_dir.path().join("other.sqlite");
    let updated: serde_json::Value = client
        .put(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({"type": "sqlite", "path": other_path}))
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(
        updated["database"]["path"],
        other_path.to_string_lossy().into_owned()
    );
    assert_eq!(updated["restart_required"], true);

    let persisted_toml = std::fs::read_to_string(&config_path)?;
    let persisted: Settings = toml::from_str(&persisted_toml)?;
    assert_eq!(
        persisted.database,
        DatabaseConfig::Sqlite(SqliteConfig {
            path: other_path.clone()
        })
    );
    assert_eq!(
        persisted.registry.data_directory,
        Settings::default()
            .registry
            .with_base_directory(temp_dir.path())
            .data_directory,
        "unrelated config sections must survive a database settings PUT"
    );

    // Switching to postgres with a password reports `password_set: true`
    // without ever echoing the password back.
    let with_password: serde_json::Value = client
        .put(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({
            "type": "postgres",
            "host": "db.example.com",
            "port": 5432,
            "database": "laks",
            "user": "laks",
            "password": "super-secret",
            "sslmode": "prefer"
        }))
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(with_password["database"]["type"], "postgres");
    assert_eq!(with_password["database"]["password_set"], true);
    assert!(
        !with_password.to_string().contains("super-secret"),
        "the response must never contain the raw password"
    );

    // Omitting `password` keeps the previously stored one.
    let password_kept: serde_json::Value = client
        .put(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({
            "type": "postgres",
            "host": "db.example.com",
            "port": 5432,
            "database": "laks",
            "user": "laks",
            "sslmode": "require"
        }))
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(password_kept["database"]["password_set"], true);
    assert_eq!(password_kept["database"]["sslmode"], "require");

    // An explicit empty string clears it.
    let password_cleared: serde_json::Value = client
        .put(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({
            "type": "postgres",
            "host": "db.example.com",
            "port": 5432,
            "database": "laks",
            "user": "laks",
            "password": "",
            "sslmode": "require"
        }))
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(password_cleared["database"]["password_set"], false);

    // Invalid configuration is rejected with a 400 problem-details body
    // instead of being persisted.
    let invalid = client
        .put(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({"type": "sqlite", "path": ""}))
        .send()
        .await?;
    assert_eq!(invalid.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        invalid
            .headers()
            .get(reqwest::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/problem+json")
    );

    // A reachable sqlite path can be tested without persisting it.
    let test_ok: serde_json::Value = client
        .post(format!(
            "{base_url}/api/v1/settings/database/test-connection"
        ))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({
            "type": "sqlite",
            "path": temp_dir.path().join("test-connection.sqlite")
        }))
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(test_ok["success"], true);

    // Testing a connection does not change the persisted settings.
    let unchanged_after_test: serde_json::Value = client
        .get(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &admin_cookie)
        .send()
        .await?
        .json()
        .await?;
    assert_eq!(unchanged_after_test["database"]["type"], "postgres");

    // test-connection also validates and rejects before attempting to connect.
    let test_invalid = client
        .post(format!(
            "{base_url}/api/v1/settings/database/test-connection"
        ))
        .header(COOKIE, &admin_cookie)
        .json(&serde_json::json!({"type": "sqlite", "path": ""}))
        .send()
        .await?;
    assert_eq!(test_invalid.status(), StatusCode::BAD_REQUEST);

    // Non-admins and unauthenticated callers are rejected for the mutating
    // endpoints too.
    let forbidden_put = client
        .put(format!("{base_url}/api/v1/settings/database"))
        .header(COOKIE, &regular_cookie)
        .json(&serde_json::json!({"type": "sqlite", "path": "irrelevant.sqlite"}))
        .send()
        .await?;
    assert_eq!(forbidden_put.status(), StatusCode::FORBIDDEN);
    let unauthenticated_test_connection = client
        .post(format!(
            "{base_url}/api/v1/settings/database/test-connection"
        ))
        .json(&serde_json::json!({"type": "sqlite", "path": "irrelevant.sqlite"}))
        .send()
        .await?;
    assert_eq!(
        unauthenticated_test_connection.status(),
        StatusCode::UNAUTHORIZED
    );

    server.abort();
    Ok(())
}

async fn login(
    client: &reqwest::Client,
    base_url: &str,
    email: &str,
    password: &str,
) -> Result<Option<String>, reqwest::Error> {
    let response = client
        .post(format!("{base_url}/api/v1/identity/login"))
        .json(&serde_json::json!({"email": email, "password": password}))
        .send()
        .await?;
    assert_eq!(response.status(), StatusCode::OK);
    Ok(response
        .headers()
        .get(SET_COOKIE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(str::to_owned))
}
