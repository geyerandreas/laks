use laks_settings::{
    seed::{Package, generate_wheel},
    settings::Settings,
};
use reqwest::{
    StatusCode,
    header::{ACCEPT, CONTENT_TYPE, COOKIE, SET_COOKIE},
};
use sha2::{Digest, Sha256};

#[tokio::test]
async fn simple_api_upload_management_and_openapi_contracts()
-> Result<(), Box<dyn std::error::Error>> {
    let temp_dir = tempfile::TempDir::new()?;
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let mut settings = Settings::default();
    settings.database =
        laks_settings::DatabaseConfig::Sqlite(laks_settings::database::SqliteConfig {
            path: temp_dir.path().join("laks.sqlite"),
        });
    settings.registry = settings.registry.with_base_directory(temp_dir.path());
    settings.setup.admin_password = "registry-test-password".to_owned();
    let base_url = format!("http://{address}");
    let server = tokio::spawn(laks::run_server_with_listener(
        laks_settings::cli::ResolvedSettings {
            settings,
            config_path: None,
        },
        listener,
    ));
    let client = reqwest::Client::new();

    let login = client
        .post(format!("{base_url}/api/v1/identity/login"))
        .json(&serde_json::json!({
            "email": "admin@example.com",
            "password": "registry-test-password"
        }))
        .send()
        .await?;
    assert_eq!(login.status(), StatusCode::OK);
    let cookie = login
        .headers()
        .get(SET_COOKIE)
        .ok_or("login did not set a cookie")?
        .to_str()?
        .split(';')
        .next()
        .ok_or("login returned an invalid cookie")?
        .to_owned();

    let current_user = client
        .get(format!("{base_url}/api/v1/identity/me"))
        .header(COOKIE, &cookie)
        .send()
        .await?;
    assert_eq!(current_user.status(), StatusCode::OK);
    let current_user: serde_json::Value = current_user.json().await?;
    assert_eq!(current_user["email"], "admin@example.com");

    let create_token = client
        .post(format!("{base_url}/api/v1/tokens"))
        .header(COOKIE, &cookie)
        .json(&serde_json::json!({
            "name": "registry test",
            "scopes": ["packages:publish"],
            "allowedPackages": ["Friendly_Bard"]
        }))
        .send()
        .await?;
    assert_eq!(create_token.status(), StatusCode::CREATED);
    let token_response: serde_json::Value = create_token.json().await?;
    assert_eq!(token_response["allowedPackages"][0], "friendly-bard");
    let token = token_response["token"].as_str().ok_or("token missing")?;

    let mut package = Package::sample();
    package.name = laks_common::NormalizedName::new("Friendly_Bard")?;
    package.description = "# Friendly Bard\n\n## Usage\n\nCall `hello()`.\n".to_owned();
    let wheel = generate_wheel(&package)?;
    let filename = "friendly-bard-0.1.0-py3-none-any.whl";
    let boundary = "laks-registry-test-boundary";
    for (version, expected) in [
        (Some("invalid"), StatusCode::BAD_REQUEST),
        (Some("0.2.0"), StatusCode::BAD_REQUEST),
    ] {
        let response = client
            .post(format!("{base_url}/api/v1/registry/legacy/"))
            .basic_auth("__token__", Some(token))
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(multipart_upload_body(boundary, filename, &wheel, version))
            .send()
            .await?;
        assert_eq!(response.status(), expected);
    }
    let body = multipart_upload_body(boundary, filename, &wheel, Some("v0.1.0"));

    let upload = client
        .post(format!("{base_url}/api/v1/registry/legacy/"))
        .basic_auth("__token__", Some(token))
        .header(
            CONTENT_TYPE,
            format!("multipart/form-data; boundary={boundary}"),
        )
        .body(body)
        .send()
        .await?;
    assert_eq!(upload.status(), StatusCode::OK);

    for version in [None, Some("")] {
        let response = client
            .post(format!("{base_url}/api/v1/registry/legacy/"))
            .basic_auth("__token__", Some(token))
            .header(
                CONTENT_TYPE,
                format!("multipart/form-data; boundary={boundary}"),
            )
            .body(multipart_upload_body(boundary, filename, &wheel, version))
            .send()
            .await?;
        assert_eq!(response.status(), StatusCode::CONFLICT);
    }

    let yank = client
        .patch(format!(
            "{base_url}/api/v1/registry/projects/friendly-bard/releases/0.1.0"
        ))
        .header(COOKIE, &cookie)
        .json(&serde_json::json!({
            "yanked": true,
            "reason": "deprecated in tests"
        }))
        .send()
        .await?;
    assert_eq!(yank.status(), StatusCode::NO_CONTENT);

    let project_url = format!("{base_url}/api/v1/registry/Friendly_Bard/");
    let project_html = client.get(&project_url).send().await?;
    assert_eq!(project_html.status(), StatusCode::OK);
    assert_eq!(
        project_html
            .headers()
            .get("vary")
            .and_then(|value| value.to_str().ok()),
        Some("Accept")
    );
    let project_html = project_html.text().await?;
    let digest = hex::encode(Sha256::digest(&wheel));
    let metadata_digest = hex::encode(Sha256::digest(
        laks_storage::pkginfo::Distribution::core_metadata(filename, &wheel)?,
    ));
    assert!(project_html.contains("Links for friendly-bard"));
    assert!(project_html.contains(&format!(
        r#"href="/packages/friendly-bard/{filename}#sha256={digest}""#
    )));
    assert!(project_html.contains(r#"data-requires-python=">=3.10""#));
    assert!(project_html.contains(r#"data-yanked="deprecated in tests""#));
    assert!(project_html.contains(&format!(r#"data-core-metadata="sha256={metadata_digest}""#)));

    let metadata_sidecar = client
        .get(format!(
            "{base_url}/packages/friendly-bard/{filename}.metadata"
        ))
        .send()
        .await?;
    assert_eq!(metadata_sidecar.status(), StatusCode::OK);
    let metadata_sidecar = metadata_sidecar.bytes().await?;
    let expected_metadata = laks_storage::pkginfo::Distribution::core_metadata(filename, &wheel)?;
    assert_eq!(metadata_sidecar.as_ref(), expected_metadata.as_slice());

    let project_json = client
        .get(&project_url)
        .header(ACCEPT, "application/vnd.pypi.simple.v1+json")
        .send()
        .await?;
    assert_eq!(project_json.status(), StatusCode::OK);
    let project_json: serde_json::Value = project_json.json().await?;
    assert_eq!(project_json["meta"]["api-version"], "1.0");
    assert_eq!(project_json["files"][0]["filename"], filename);
    assert_eq!(project_json["files"][0]["hashes"]["sha256"], digest);
    assert_eq!(project_json["files"][0]["requires-python"], ">=3.10");
    assert!(project_json["files"][0].get("requires_python").is_none());
    assert_eq!(project_json["files"][0]["yanked"], "deprecated in tests");
    assert_eq!(
        project_json["files"][0]["core-metadata"]["sha256"],
        metadata_digest
    );
    assert_eq!(
        project_json["files"][0]["url"],
        format!("/packages/friendly-bard/{filename}")
    );

    let laks_metadata = client
        .get(&project_url)
        .header(ACCEPT, "application/vnd.laks.v1+json")
        .send()
        .await?;
    assert_eq!(laks_metadata.status(), StatusCode::OK);
    let laks_metadata: serde_json::Value = laks_metadata.json().await?;
    assert_eq!(
        laks_metadata["files"][0]["metadata"]["description"]
            .as_str()
            .map(str::trim),
        Some(package.description.trim())
    );
    assert_eq!(
        laks_metadata["files"][0]["metadata"]["description_content_type"],
        "text/markdown; charset=UTF-8; variant=GFM"
    );

    let root_html = client
        .get(format!("{base_url}/api/v1/registry/"))
        .send()
        .await?;
    assert_eq!(root_html.status(), StatusCode::OK);
    assert!(
        root_html
            .text()
            .await?
            .contains(r#"href="/api/v1/registry/friendly-bard/">friendly-bard</a>"#)
    );

    let project_metadata = client
        .get(format!("{base_url}/api/v1/registry/Friendly_Bard/json"))
        .send()
        .await?;
    assert_eq!(project_metadata.status(), StatusCode::OK);
    let project_metadata: serde_json::Value = project_metadata.json().await?;
    assert_eq!(project_metadata["info"]["name"], "friendly-bard");
    assert_eq!(project_metadata["info"]["version"], "0.1.0");
    assert_eq!(project_metadata["info"]["author"], "Example Author");
    assert_eq!(
        project_metadata["info"]["description"]
            .as_str()
            .map(str::trim),
        Some(package.description.trim())
    );
    assert_eq!(
        project_metadata["info"]["description_content_type"],
        "text/markdown; charset=UTF-8; variant=GFM"
    );
    assert_eq!(
        project_metadata["info"]["project_urls"],
        serde_json::json!({})
    );
    assert_eq!(project_metadata["info"]["yanked"], true);
    assert_eq!(project_metadata["urls"][0]["digests"]["sha256"], digest);
    assert_eq!(
        project_metadata["urls"][0]["yanked_reason"],
        "deprecated in tests"
    );

    let release_metadata = client
        .get(format!(
            "{base_url}/api/v1/registry/Friendly_Bard/0.1.0/json"
        ))
        .send()
        .await?;
    assert_eq!(release_metadata.status(), StatusCode::OK);
    let release_metadata: serde_json::Value = release_metadata.json().await?;
    assert_eq!(release_metadata["info"]["version"], "0.1.0");
    assert_eq!(
        release_metadata["releases"]["0.1.0"][0]["filename"],
        filename
    );

    let yank_without_reason = client
        .patch(format!(
            "{base_url}/api/v1/registry/projects/friendly-bard/releases/0.1.0"
        ))
        .header(COOKIE, &cookie)
        .json(&serde_json::json!({ "yanked": true }))
        .send()
        .await?;
    assert_eq!(yank_without_reason.status(), StatusCode::NO_CONTENT);
    let project_json = client
        .get(&project_url)
        .header(ACCEPT, "application/vnd.pypi.simple.v1+json")
        .send()
        .await?;
    let project_json: serde_json::Value = project_json.json().await?;
    assert_eq!(project_json["files"][0]["yanked"], true);

    let root_json = client
        .get(format!("{base_url}/api/v1/registry/"))
        .header(ACCEPT, "application/vnd.pypi.simple.v1+json")
        .send()
        .await?;
    let root_json: serde_json::Value = root_json.json().await?;
    assert_eq!(root_json["projects"][0]["name"], "friendly-bard");

    let tokens = client
        .get(format!("{base_url}/api/v1/tokens"))
        .header(COOKIE, &cookie)
        .send()
        .await?;
    assert_eq!(tokens.status(), StatusCode::OK);
    let tokens: serde_json::Value = tokens.json().await?;
    assert_eq!(tokens[0]["name"], "registry test");
    assert!(tokens[0].get("token").is_none());
    assert!(tokens[0].get("token_hash").is_none());

    let openapi = client
        .get(format!("{base_url}/api/openapi.json"))
        .send()
        .await?;
    assert_eq!(openapi.status(), StatusCode::OK);
    let openapi: serde_json::Value = openapi.json().await?;
    assert_eq!(openapi["openapi"], "3.1.0");
    let paths = openapi["paths"]
        .as_object()
        .ok_or("OpenAPI paths missing")?;
    assert!(paths.contains_key("/api/v1/registry/"));
    assert!(paths.contains_key("/api/v1/registry/{project}/"));
    assert!(paths.contains_key("/api/v1/registry/upload"));
    assert!(!paths.contains_key("/api/v1/registry/simple/"));
    assert!(paths.contains_key("/api/v1/registry/legacy/"));
    assert!(paths.contains_key("/api/v1/registry/{project}/json"));
    assert!(paths.contains_key("/api/v1/registry/{project}/{version}/json"));
    assert!(!paths.contains_key("/api/v1/registry/pypi/{project}/json"));
    assert!(!paths.contains_key("/api/v1/registry/pypi/{project}/{version}/json"));
    assert!(paths.contains_key("/api/v1/tokens/"));
    assert!(paths.contains_key("/api/v1/registry/projects/{project}/releases/{version}"));
    assert!(paths["/api/v1/identity/me"].get("get").is_some());
    assert!(paths["/api/v1/identity/me"].get("patch").is_none());
    assert!(paths["/api/v1/identity/me/update"].get("post").is_some());
    assert!(!paths.contains_key("/api/v1/users/me"));

    let docs = client.get(format!("{base_url}/api/docs")).send().await?;
    assert_eq!(docs.status(), StatusCode::OK);
    assert!(
        docs.headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok())
            .is_some_and(|value| value.starts_with("text/html"))
    );

    let delete_release = client
        .delete(format!(
            "{base_url}/api/v1/registry/projects/friendly-bard/releases/0.1.0"
        ))
        .header(COOKIE, &cookie)
        .send()
        .await?;
    assert_eq!(delete_release.status(), StatusCode::NO_CONTENT);
    let deleted_artifact = client
        .get(format!("{base_url}/packages/friendly-bard/{filename}"))
        .send()
        .await?;
    assert_eq!(deleted_artifact.status(), StatusCode::NOT_FOUND);

    server.abort();
    Ok(())
}

fn multipart_upload_body(
    boundary: &str,
    filename: &str,
    content: &[u8],
    version: Option<&str>,
) -> Vec<u8> {
    let mut body = Vec::new();

    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!(
            "Content-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\n\
             Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(content);
    body.extend_from_slice(b"\r\n");
    append_multipart_field(&mut body, boundary, ":action", "file_upload");
    append_multipart_field(&mut body, boundary, "name", "Friendly_Bard");
    if let Some(version) = version {
        append_multipart_field(&mut body, boundary, "version", version);
    }
    append_multipart_field(&mut body, boundary, "requires_python", ">=3.10");
    let digest = hex::encode(Sha256::digest(content));
    append_multipart_field(&mut body, boundary, "sha256_digest", &digest);
    body.extend_from_slice(format!("--{boundary}--\r\n").as_bytes());
    body
}

fn append_multipart_field(body: &mut Vec<u8>, boundary: &str, name: &str, value: &str) {
    body.extend_from_slice(format!("--{boundary}\r\n").as_bytes());
    body.extend_from_slice(
        format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n").as_bytes(),
    );
    body.extend_from_slice(value.as_bytes());
    body.extend_from_slice(b"\r\n");
}
