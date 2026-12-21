# laks

**laks** (pronounced [lɑɡ̊s])

[![image](https://img.shields.io/pypi/l/ruff.svg)](https://github.com/astral-sh/ruff/blob/main/LICENSE)
[![CI](https://github.com/geyerandreas/laks/actions/workflows/ci.yml/badge.svg)](https://github.com/geyerandreas/laks/actions/workflows/ci.yml)

## Features

tba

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

### GitHub sign-in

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

## Contributing

tba

## License

[MIT](LICENSE)
