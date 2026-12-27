<div align="center"> <!-- rumdl-disable-line first-line-heading --> <!-- rumdl-disable-line no-inline-html -->

# laks

[![image](https://img.shields.io/pypi/l/ruff.svg)](https://github.com/astral-sh/ruff/blob/main/LICENSE)
[![CI](https://github.com/geyerandreas/laks/actions/workflows/ci.yml/badge.svg)](https://github.com/geyerandreas/laks/actions/workflows/ci.yml)

**[Getting Started](#getting-started) • [Documentation](https://geyerandreas.github.io/laks/)**

</div>

Self-hosted Python package registry with a modern web UI, management API, and
support for GitHub sign-in. Laks is a Rust web application built with Axum and
Tokio, and a Vue 3 frontend built with Vite. It is designed to be
lightweight, fast, and easy to deploy.

## Getting Started

To start the development server you just run

```sh
bacon run-long
```

## Production container

Pushing a `v*` tag publishes multi-platform images to
`ghcr.io/geyerandreas/laks`, including versioned tags and `latest`. The image
can also be published manually from the Actions tab. Set `LAKS_ADMIN_PASSWORD`
before the first start and persist `/app/.laks` for the database and uploaded
packages. GHCR packages are private by default; make the package public in
GitHub package settings if anonymous pulls are needed:

```sh
docker run --publish 8080:8080 \
  --env LAKS_ADMIN_PASSWORD \
  --volume laks-data:/app/.laks \
  ghcr.io/geyerandreas/laks:latest
```

## Locking GitHub Actions

Workflow action versions are tracked in `.github/workflows/actions.lock`. The
`gh actions-lock` GitHub CLI extension records the verified commit for each
direct and transitive action used by our workflows, helping detect changed or
incomplete pins.

Install the extension and update the lockfile after adding a workflow or
changing an action's `uses:` reference:

```sh
gh extension install github/gh-actions-lock
gh actions-lock
gh actions-lock --verify
```

Commit `actions.lock` together with the workflow changes. `--verify` checks
pins against GitHub; `--verify-local` can be used for a network-free check that
every action reference has a lockfile entry, but does not verify the pins
themselves.

## Usage

The public index is available at `/api/v1/registry/` (HTML and PEP 691 JSON),
and Warehouse-compatible metadata is available at
`/api/v1/registry/<project>/json` and
`/api/v1/registry/<project>/<version>/json`. Configure installers with the
Simple API URL:

```sh
python -m pip install --index-url https://registry.example.com/api/v1/registry/ your-package
```

Publish distributions with Twine's legacy multipart endpoint and a publish
token created in the management API:

```sh
TWINE_USERNAME=__token__ TWINE_PASSWORD="$LAKS_TOKEN" \
  python -m twine upload --repository-url https://registry.example.com/api/v1/registry/legacy/ dist/*
```

Interactive OpenAPI documentation for the management API is served at
`/api/docs`; the OpenAPI 3.1 document is at `/api/openapi.json`.

## Configuration

### Custom settings

You can generate custom settings via

```sh
cargo run -p laks config init
```

This will create a `laks.toml`.
To use this while developing, run the following:

```sh
bacon run-long -- -c laks.toml
```

## Email providers

Mail delivery is optional. Set `provider` to `smtp` (the default), `resend`, or
`aws_ses` under `[mail]`. Credentials are omitted from `laks config show`; in
production, provide them through environment variables.

Resend uses its HTTPS API:

```toml
[mail]
enabled = true
provider = "resend"
from = "no-reply@example.com"
api_key = "..."
```

Set `LAKS_RESEND_API_KEY` and optionally `LAKS_EMAIL_FROM` to override those
values.

AWS SES uses its SMTP endpoint and SES-generated SMTP credentials:

```toml
[mail]
enabled = true
provider = "aws_ses"
region = "eu-central-1"
from = "no-reply@example.com"
username = "..."
password = "..."
```

Use the SES SMTP username and password, not regular AWS IAM access keys.
`LAKS_AWS_SES_REGION`, `LAKS_AWS_SES_SMTP_USERNAME`, and
`LAKS_AWS_SES_SMTP_PASSWORD` can provide them outside the config file.

For a regular SMTP relay:

```toml
[mail]
enabled = true
provider = "smtp"
host = "smtp.example.com"
port = 587
from = "no-reply@example.com"
authentication = true
tls = "starttls"
username = "mailer"
password = "..."
```

`LAKS_SMTP_HOST`, `LAKS_SMTP_PORT`, `LAKS_SMTP_FROM`,
`LAKS_SMTP_AUTHENTICATION`, `LAKS_SMTP_TLS`,
`LAKS_SMTP_USERNAME`, and `LAKS_SMTP_PASSWORD` override their corresponding
SMTP `laks.toml` values.

Mail is enabled by default when its settings are present. Set `enabled = false`
to skip provider validation and disable mail delivery. When enabled, all
required provider settings must be present and valid.
`tls = "starttls"` is the production default (usually port 587).
Use `tls = "smtps"` for implicit TLS (usually port 465), or `tls = "none"` only
for a trusted local SMTP service such as Mailpit.

## GitHub sign-in

GitHub sign-in uses OAuth 2.0 authorization-code flow (GitHub does not provide
an OIDC ID token for this flow). Configure a GitHub OAuth App with a callback
URL matching `oauth2.redirect_uri`, then set:

```toml
[oauth2]
enabled = true
client_id = "your-github-oauth-app-client-id"
client_secret = "your-github-oauth-app-client-secret"
redirect_uri = "https://laks.example.com/api/v1/identity/github/callback"
```

The default scopes are `read:user` and `user:email`. The callback only creates
an account from a verified primary GitHub email. If that email already belongs
to another Laks account, users must first sign in to that account; OAuth sign-in
does not silently link accounts by matching email addresses.

For local UI development, register
`http://localhost:3000/api/v1/identity/github/callback` as the callback URL so
the Vite `/api` proxy forwards the callback to the backend. Set
`LAKS_COOKIE_SECURE=true` when serving the application over HTTPS.

## Email templates

Email templates are Vue files in `ui/src/emails`. Run `bun run dev` from
`ui/` to preview them at `http://localhost:3001`.

`bun run build` compiles email-safe HTML files into the ignored
`crates/laks/templates` directory. Run it before any Cargo build or test
because the Rust binary embeds those generated files. Docker and CI do this
automatically.

## Contributing

tba

## License

[MIT](LICENSE)
