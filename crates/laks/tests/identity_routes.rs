use std::{
    env,
    io::{Read, Write},
    net::TcpStream,
    time::Duration,
};

use laks_settings::{DatabaseConfig, database::SqliteConfig, settings::Settings};

struct HttpResponse {
    status: u16,
    headers: String,
}

async fn request(
    address: String,
    method: &'static str,
    path: &'static str,
    body: &'static str,
    cookie: Option<String>,
) -> HttpResponse {
    tokio::task::spawn_blocking(move || {
        let mut stream = TcpStream::connect(address).expect("connect to test server");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("set read timeout");

        let cookie_header = cookie.map_or_else(String::new, |value| {
            format!("Cookie: auth_token={value}\r\n")
        });
        write!(
            stream,
            "{method} {path} HTTP/1.1\r\nHost: localhost\r\n\
             Content-Type: application/json\r\nContent-Length: {}\r\n\
             Connection: close\r\n{cookie_header}\r\n{body}",
            body.len()
        )
        .expect("write HTTP request");

        let mut response = String::new();
        stream
            .read_to_string(&mut response)
            .expect("read HTTP response");
        let (head, _) = response
            .split_once("\r\n\r\n")
            .expect("HTTP response headers");
        let mut lines = head.lines();
        let status = lines
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|value| value.parse().ok())
            .expect("HTTP response status");

        HttpResponse {
            status,
            headers: lines.collect::<Vec<_>>().join("\n"),
        }
    })
    .await
    .expect("HTTP request task")
}

fn auth_cookie(response: &HttpResponse) -> String {
    response
        .headers
        .lines()
        .find_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("set-cookie")
                .then(|| value.trim().split(';').next()?.strip_prefix("auth_token="))
                .flatten()
                .map(str::to_owned)
        })
        .expect("authentication cookie")
}

#[tokio::test]
async fn identity_routes_support_authentication_and_password_change() {
    let temp_dir = tempfile::TempDir::new().expect("temporary test directory");
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind test listener");
    let address = listener.local_addr().expect("test listener address");
    let mut settings = Settings::default();
    settings.database = DatabaseConfig::Sqlite(SqliteConfig {
        path: temp_dir.path().join("laks.sqlite"),
    });
    settings.registry = settings.registry.with_base_directory(temp_dir.path());

    // SAFETY: this integration test is the only test in its binary and sets the
    // server's required secret before starting it.
    unsafe { env::set_var("LAKS_JWT_SECRET", "identity-route-test-secret") };
    let server = tokio::spawn(laks::run_server_with_listener(
        laks_settings::cli::ResolvedSettings { settings },
        listener,
    ));
    let address = address.to_string();

    let unauthenticated_me = request(address.clone(), "GET", "/api/v1/identity/me", "", None).await;
    assert_eq!(unauthenticated_me.status, 401);

    let unauthenticated_password_change = request(
        address.clone(),
        "POST",
        "/api/v1/identity/change-password",
        r#"{"currentPassword":"old-password","newPassword":"new-password"}"#,
        None,
    )
    .await;
    assert_eq!(unauthenticated_password_change.status, 401);

    let registration = request(
        address.clone(),
        "POST",
        "/api/v1/identity/register",
        r#"{"name":"Identity Test","email":"identity@example.com","password":"old-password"}"#,
        None,
    )
    .await;
    assert_eq!(registration.status, 201);

    let login = request(
        address.clone(),
        "POST",
        "/api/v1/identity/login",
        r#"{"email":"identity@example.com","password":"old-password"}"#,
        None,
    )
    .await;
    assert_eq!(login.status, 200);
    let cookie = auth_cookie(&login);

    let authenticated_me = request(
        address.clone(),
        "GET",
        "/api/v1/identity/me",
        "",
        Some(cookie.clone()),
    )
    .await;
    assert_eq!(authenticated_me.status, 200);

    let short_password = request(
        address.clone(),
        "POST",
        "/api/v1/identity/change-password",
        r#"{"currentPassword":"old-password","newPassword":"short"}"#,
        Some(cookie.clone()),
    )
    .await;
    assert_eq!(short_password.status, 400);

    let invalid_password_change = request(
        address.clone(),
        "POST",
        "/api/v1/identity/change-password",
        r#"{"currentPassword":"incorrect-password","newPassword":"new-password"}"#,
        Some(cookie.clone()),
    )
    .await;
    assert_eq!(invalid_password_change.status, 401);

    let password_change = request(
        address.clone(),
        "POST",
        "/api/v1/identity/change-password",
        r#"{"currentPassword":"old-password","newPassword":"new-password"}"#,
        Some(cookie.clone()),
    )
    .await;
    assert_eq!(password_change.status, 204);

    let old_session = request(
        address.clone(),
        "GET",
        "/api/v1/identity/me",
        "",
        Some(cookie),
    )
    .await;
    assert_eq!(old_session.status, 401);

    let old_password_login = request(
        address.clone(),
        "POST",
        "/api/v1/identity/login",
        r#"{"email":"identity@example.com","password":"old-password"}"#,
        None,
    )
    .await;
    assert_eq!(old_password_login.status, 401);

    let updated_login = request(
        address.clone(),
        "POST",
        "/api/v1/identity/login",
        r#"{"email":"identity@example.com","password":"new-password"}"#,
        None,
    )
    .await;
    assert_eq!(updated_login.status, 200);

    let updated_cookie = auth_cookie(&updated_login);
    let logout = request(
        address.clone(),
        "POST",
        "/api/v1/identity/logout",
        "",
        Some(updated_cookie.clone()),
    )
    .await;
    assert_eq!(logout.status, 200);
    let cleared_cookie = auth_cookie(&logout);
    assert!(
        cleared_cookie.is_empty(),
        "logout should clear the auth cookie"
    );
    assert_eq!(
        request(
            address.clone(),
            "GET",
            "/api/v1/identity/me",
            "",
            Some(updated_cookie),
        )
        .await
        .status,
        401
    );
    assert_eq!(
        request(
            address.clone(),
            "GET",
            "/api/v1/identity/me",
            "",
            Some(cleared_cookie),
        )
        .await
        .status,
        401
    );

    for (path, body) in [
        ("/api/v1/identity/verify-email", r#"{"token":"test-token"}"#),
        (
            "/api/v1/identity/resend-verification",
            r#"{"email":"identity@example.com"}"#,
        ),
        (
            "/api/v1/identity/forgot-password",
            r#"{"email":"identity@example.com"}"#,
        ),
        (
            "/api/v1/identity/request-password-reset",
            r#"{"email":"identity@example.com"}"#,
        ),
        (
            "/api/v1/identity/reset-password",
            r#"{"token":"test-token","newPassword":"new-password"}"#,
        ),
    ] {
        assert_eq!(
            request(address.clone(), "POST", path, body, None)
                .await
                .status,
            501
        );
    }

    server.abort();
    assert!(matches!(server.await, Err(error) if error.is_cancelled()));
}
