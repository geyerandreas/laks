//! `OpenAPI` contract tests complementary to `registry_api.rs`'s existing
//! path/tag assertions. `crates/laks/src/lib.rs` keeps `mod openapi` private,
//! so (as with every other integration test in this crate) this goes
//! through a real, booted HTTP server rather than calling `ApiDoc::openapi`
//! directly.
//!
//! `run_server_with_listener` calls `tracing_subscriber::fmt()....init()`,
//! which panics if a global subscriber is already installed in the process.
//! Every other integration test file in this crate works around that by
//! having exactly one `#[tokio::test]` per file (= per process, since each
//! integration test file is its own binary); this file instead boots a
//! single shared server once, on a dedicated background thread, and shares
//! its base URL across all the `#[tokio::test]` functions below via a
//! `OnceLock`.
use laks_settings::{DatabaseConfig, database::SqliteConfig, settings::Settings};
use reqwest::{StatusCode, header::SET_COOKIE};
use std::sync::OnceLock;
use utoipa::openapi::OpenApi;

const ADMIN_PASSWORD: &str = "openapi-test-password";

fn shared_server_base_url() -> &'static str {
    static BASE_URL: OnceLock<String> = OnceLock::new();
    BASE_URL.get_or_init(|| {
        let temp_dir = tempfile::TempDir::new().expect("create temporary test directory");
        let std_listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind test listener");
        std_listener
            .set_nonblocking(true)
            .expect("set listener nonblocking");
        let address = std_listener.local_addr().expect("test listener address");

        let mut settings = Settings::default();
        settings.database = DatabaseConfig::Sqlite(SqliteConfig {
            path: temp_dir.path().join("laks.sqlite"),
        });
        settings.registry = settings.registry.with_base_directory(temp_dir.path());
        settings.setup.admin_password = ADMIN_PASSWORD.to_owned();

        // The server, and the storage directory it reads from, must outlive
        // every test in this file, so intentionally leak both: that is
        // exactly the lifetime this shared fixture needs.
        Box::leak(Box::new(temp_dir));
        std::thread::spawn(move || {
            let runtime = tokio::runtime::Runtime::new().expect("build background test runtime");
            runtime.block_on(async move {
                let listener = tokio::net::TcpListener::from_std(std_listener)
                    .expect("convert std listener to a tokio listener");
                laks::run_server_with_listener(
                    laks_settings::cli::ResolvedSettings {
                        settings,
                        config_path: None,
                    },
                    listener,
                )
                .await;
            });
        });

        format!("http://{address}")
    })
}

async fn fetch_openapi_json(client: &reqwest::Client) -> serde_json::Value {
    client
        .get(format!("{}/api/openapi.json", shared_server_base_url()))
        .send()
        .await
        .expect("fetch /api/openapi.json")
        .json()
        .await
        .expect("parse OpenAPI response body as JSON")
}

/// The served `/api/openapi.json` document must deserialize into utoipa's
/// own `OpenApi` model, i.e. it is not just syntactically valid JSON but
/// structurally a valid `OpenAPI` document as utoipa itself understands it.
///
/// KNOWN BUG (found by this test, not fixed here per tests-first scope):
/// this currently fails with `data did not match any variant of untagged
/// enum RefOr` while parsing `components.schemas.PackageFileJson`. The
/// `yanked: Option<serde_json::Value>` field on
/// `crates/laks/src/routes/registry.rs::PackageFileJson` has no `#[schema]`
/// override, so utoipa's `ToSchema` derive emits a bare "any" schema for it
/// (serialized as `{}`, since `Object::schema_type`'s
/// `skip_serializing_if = "SchemaType::is_any_value"` omits the `type` key
/// entirely). But `utoipa::openapi::schema::Object::schema_type` has no
/// `#[serde(default)]`, so deserializing that same `{}` back through
/// utoipa's own `Schema`/`Object`/`RefOr` types fails: no variant of the
/// `#[serde(untagged)]` `Schema` enum accepts an object missing `type`.
/// utoipa's generator and its own deserializer therefore disagree about
/// what a valid `Object` schema looks like, so the document utoipa itself
/// produces cannot round-trip through its own `OpenApi` model (and any
/// utoipa-based tooling parsing this document would hit the same error).
/// This is exposed by production's choice of `Option<Value>` for `yanked`;
/// fixing it (e.g. an explicit `#[schema(value_type = ...)]` override, or
/// upgrading/patching utoipa) is a production change out of scope here.
#[tokio::test]
async fn openapi_document_is_structurally_valid() -> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();
    let body = fetch_openapi_json(&client).await;

    let parsed: OpenApi = serde_json::from_value(body)?;
    assert!(
        parsed.openapi == utoipa::openapi::OpenApiVersion::Version31,
        "expected the document to declare OpenAPI 3.1.0"
    );
    let components = parsed.components.ok_or("expected a components section")?;
    assert!(
        components.security_schemes.contains_key("session_cookie"),
        "expected the session_cookie security scheme to be documented"
    );
    Ok(())
}

/// Every operation tag referenced by at least one path in the document must
/// also appear on the operations the route modules actually register, so a
/// renamed/removed tag in a `#[utoipa::path(...)]` annotation is caught here
/// instead of silently vanishing from the generated docs.
#[tokio::test]
async fn openapi_document_exposes_the_expected_operation_tags()
-> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();
    let openapi = fetch_openapi_json(&client).await;

    let paths = openapi["paths"].as_object().ok_or("expected paths")?;
    let tags: std::collections::HashSet<String> = paths
        .values()
        .filter_map(serde_json::Value::as_object)
        .flat_map(|path_item| path_item.values())
        .filter_map(|operation| operation.get("tags"))
        .filter_map(serde_json::Value::as_array)
        .flatten()
        .filter_map(|tag| tag.as_str())
        .map(ToOwned::to_owned)
        .collect();

    for expected_tag in [
        "health", "identity", "registry", "settings", "tokens", "users",
    ] {
        assert!(
            tags.contains(expected_tag),
            "expected tag {expected_tag:?} to be documented, got {tags:?}"
        );
    }
    Ok(())
}

/// KNOWN BUG (found by this test, not fixed here per tests-first scope):
/// the `OpenAPI` document (`crates/laks/src/openapi.rs`) documents the
/// `session_cookie` security scheme as using a cookie named `session_id`,
/// but the server actually issues and reads its auth cookie under the name
/// `auth_token` (`AUTH_COOKIE_NAME` in `crates/laks/src/routes/identity.rs`,
/// and the real `Set-Cookie` header asserted below). Any client generated
/// from this `OpenAPI` document would look for the wrong cookie name. This
/// test is intentionally left failing to document the drift; fixing it is a
/// production change (either rename the documented cookie, or rename
/// `AUTH_COOKIE_NAME`) out of scope for this test suite.
#[tokio::test]
async fn documented_session_cookie_name_matches_the_real_auth_cookie()
-> Result<(), Box<dyn std::error::Error>> {
    let client = reqwest::Client::new();
    let openapi = fetch_openapi_json(&client).await;
    let documented_cookie_name = openapi["components"]["securitySchemes"]["session_cookie"]["name"]
        .as_str()
        .ok_or("expected components.securitySchemes.session_cookie.name")?
        .to_owned();

    let login = client
        .post(format!(
            "{}/api/v1/identity/login",
            shared_server_base_url()
        ))
        .json(&serde_json::json!({
            "email": "admin@example.com",
            "password": ADMIN_PASSWORD
        }))
        .send()
        .await?;
    assert_eq!(login.status(), StatusCode::OK);
    let set_cookie = login
        .headers()
        .get(SET_COOKIE)
        .ok_or("login did not set a cookie")?
        .to_str()?
        .to_owned();
    let actual_cookie_name = set_cookie
        .split('=')
        .next()
        .ok_or("expected a cookie name before '='")?;

    assert_eq!(
        documented_cookie_name, actual_cookie_name,
        "the documented session cookie name must match the cookie the server actually sets"
    );
    Ok(())
}
