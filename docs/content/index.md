---
seo:
  title: Laks - The self-hosted Python registry
  description: Host, publish, and install Python packages with a modern
    Rust and Vue implementation built for private registries.
---

::warning
Laks is under active development. Package workflows and dashboard metrics are
not yet complete. Do not expose this development build to untrusted networks.
::

::u-page-hero

#title

The self-hosted Python package registry

#description

Build a private Python package workflow with a Rust/Axum backend, a modern
Vue interface, SQLite-backed accounts and metadata, and PEP-compatible package
routes.

#links
  :::u-button
  ---
  color: neutral
  size: xl
  to: /getting-started/introduction
  trailing-icon: i-lucide-arrow-right
  ---
  Get started
  :::

  :::u-button
  ---
  color: neutral
  size: xl
  to: /essentials/api
  trailing-icon: i-lucide-book-open
  variant: outline
  ---
  Explore the API
  :::
::

::u-page-section

#title

Built for modern Python tooling

#description

Use familiar package clients and publishing workflows with Laks package routes.

#features
  :::u-page-feature
  ---
  icon: i-lucide-terminal
  ---
  #title
  PEP-compatible installs

  #description
  Serve projects through the Python Simple Repository API, with HTML and PEP
  691 JSON responses.
  :::

  :::u-page-feature
  ---
  icon: i-lucide-package-plus
  ---
  #title
  Token-based publishing

  #description
  Create scoped API tokens and publish distributions with Twine or the `uv`
  publish command.
  :::

  :::u-page-feature
  ---
  icon: i-lucide-code-xml
  ---
  #title
  Open API documentation

  #description
  Browse the generated OpenAPI 3.1 document and Swagger UI from the running
  backend.
  :::
::

### Why teams choose a private Laks registry

#### Account-first registry operations

Create and manage users, sign in with a password or GitHub OAuth, and issue API
tokens for package publishing. The management interface keeps registry
credentials separate from the main application account.

#### Direct package workflow

Publish distributions to an authenticated upload endpoint, expose projects
through the Simple API, and serve uploaded files through Laks package routes.

#### Transparent project status

Laks documents what works today and what remains under development. The
dashboard uses sample package data, and registry authorization is still being
completed before the project is production-ready.

---

### Architecture at a glance

| **Layer** | **Current implementation** |
| :--- | :--- |
| Backend | Rust, Axum, and Tokio |
| Package API | Python Simple Repository API with HTML and PEP 691 JSON |
| Metadata | SQLite |
| Package storage | Local filesystem |
| Identity | Password accounts and GitHub OAuth |
| Publishing | Scoped API tokens |
| API | OpenAPI 3.1 and Swagger UI |
| Web interface | Vue 3 and Nuxt |

---

### Start with Laks

#### 1. Initialize the server

Set a strong initial administrator password and generate the default
configuration:

```bash
export LAKS_ADMIN_PASSWORD="replace-with-a-strong-password"
cargo run -p laks -- config init
cargo run -p laks -- -c laks.toml start
```

#### 2. Start the web interface

```bash
cd ui
bun install
bun run dev
```

Open `http://localhost:3000`. The UI uses the backend at
`http://localhost:8080` by default.

#### 3. Install and publish packages

Configure `pip` or `uv` with the public Simple API:

```bash
python -m pip install \
  --index-url https://laks.example.com/api/v1/registry/ \
  your-package
```

Publish a distribution with a package publishing token:

```bash
TWINE_USERNAME=__token__ TWINE_PASSWORD="$LAKS_PUBLISH_TOKEN" \
  python -m twine upload \
  --repository-url https://laks.example.com/api/v1/registry/upload \
  dist/*
```

---

### Explore Laks

* [Run Laks locally](/getting-started/installation)
* [Understand package support](/essentials/python-packages)
* [Review the management API](/essentials/api)
* [Explore the web interface](/essentials/dashboard)
