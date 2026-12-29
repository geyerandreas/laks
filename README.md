<div align="center"> <!-- rumdl-disable-line first-line-heading --> <!-- rumdl-disable-line no-inline-html -->

# laks

[![image](https://img.shields.io/pypi/l/ruff.svg)](https://github.com/astral-sh/ruff/blob/main/LICENSE)
[![CI](https://github.com/geyerandreas/laks/actions/workflows/ci.yml/badge.svg)](https://github.com/geyerandreas/laks/actions/workflows/ci.yml)

**[Quick Start](#quick-start) • [Documentation](https://geyerandreas.github.io/laks/)**

</div>

Self-hosted Python package registry with a modern web UI, management API, and
support for GitHub sign-in. Laks is a Rust web application built with Axum and
Tokio, and a Vue 3 frontend built with Vite. It is designed to be
lightweight, fast, and easy to deploy.

## Quick Start

<!-- ```sh
# docker run -d \
#   --publish 8080:8080 \
#   --volume laks-data:/app/.laks \
#   ghcr.io/geyerandreas/laks:sha-a0ad273
```

Open <http://localhost:8080>, login with the created admin account. -->

## Production container

Pushing a `v*` tag publishes a `linux/amd64` image to
`ghcr.io/geyerandreas/laks`. Stable semantic version tags also update `latest`;
prereleases do not. The image can also be published manually from the Actions
tab using a SHA tag. The runtime has no shell and runs as UID/GID `10001`.
Set `LAKS_ADMIN_PASSWORD` before the first start and persist `/app/.laks` for
the database and uploaded packages. Existing volumes or bind mounts must be
writable by UID/GID `10001`. GHCR packages are private by default; make the
package public in GitHub package settings if anonymous pulls are needed:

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

The package details page includes version-specific pip and uv install commands,
distribution file details, and dependency metadata. Package descriptions
support GitHub-flavored Markdown and CommonMark rendering according to their
content type; other formats are shown as plain text.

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

### Database

Laks supports SQLite (the default, zero-configuration backend) and
PostgreSQL. Both share one set of SeaORM migrations
(`crates/db/migration`), which run automatically at startup.

> [!IMPORTANT]
> Databases created by the earlier SQLx migrations cannot be upgraded. Start
> with a fresh database.

```toml
[database]
type = "sqlite"
path = "./.laks/laks.sqlite"
```

```toml
[database]
type = "postgres"
host = "localhost"
port = 5432
database = "laks"
user = "laks"
password = "..."
sslmode = "prefer"
```

Like mail credentials, the Postgres password is omitted from `laks config
show`, `config init`, and the settings API; set it through the config file or
an environment variable. `sslmode` accepts `disable`, `allow`, `prefer`
(default), `require`, `verify-ca`, and `verify-full`.

Configuration precedence is **environment variable > `laks.toml` > built-in
defaults**. `LAKS_DATABASE_TYPE` switches the active backend outright; when
set, unset per-field variables fall back to that backend's defaults rather
than leftover values from the other backend.

| Environment variable     | Overrides                  |
| ------------------------ | --------------------------- |
| `LAKS_DATABASE_TYPE`     | `database.type` (`sqlite` or `postgres`) |
| `LAKS_SQLITE_PATH`       | `database.path` (sqlite)   |
| `LAKS_POSTGRES_HOST`     | `database.host` (postgres) |
| `LAKS_POSTGRES_PORT`     | `database.port` (postgres) |
| `LAKS_POSTGRES_DATABASE` | `database.database` (postgres) |
| `LAKS_POSTGRES_USER`     | `database.user` (postgres) |
| `LAKS_POSTGRES_PASSWORD` | `database.password` (postgres) |
| `LAKS_POSTGRES_SSLMODE`  | `database.sslmode` (postgres) |

Administrators can also review and update the database configuration from the
web UI (**Settings → Database**) or directly via the management API:
`GET`/`PUT /api/v1/settings/database` and
`POST /api/v1/settings/database/test-connection` (all admin-only). The UI and
API report which fields are currently pinned by an environment variable, and
flag when a saved change requires a restart to take effect — changing the
backend type or connection details never reconnects a running process.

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

External code contributions are not open yet, as we are still stabilizing the
internal APIs and preparing contributor tooling across frontend and backend.

Contributions will be very welcome in the near future, and we are actively putting together:

• [CONTRIBUTING.md](CONTRIBUTING.md) with architecture notes, coding conventions, and the pull request workflow
• Local development setup covering backend and frontend tests
• Starter issues labeled {{good first issue}} and {{help wanted}} once the contribution guide lands

## License

Released under the MIT License. See [LICENSE](LICENSE) for the full text.
